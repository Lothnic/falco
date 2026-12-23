# Hinglish refiner pipeline

This experiment adapts Phonon's teacher-supervision recipe to Hindi-English
code switching. The scripts prepare data, train a refiner, and evaluate it.
The app uses a trained model only after a separate export and integration step.

## What Phonon actually trained

Phonon's original 1.0 refiner fine-tuned LiquidAI/LFM3-1.7B Instruct with
rank-16 LoRA over all linear layers, learning rate 2e-4, two epochs, batch
size 16, and maximum length 1024. Its 76,960 examples combined 38,480
teacher-labelled examples across four writing modes with an equally sized
replay mix. DeepSeek generated intended-text targets from Parakeet
transcripts of public audio and synthetic dictations under a written spec.
Targets passed edit gates. The earlier mix included term repairs and hard
negatives. [Original recipe](https://huggingface.co/Infatoshi/phonon-refiner-1.7b/blob/2b0ab74/phonon_refiner.json)

The current `en_v6_avg` recipe adds a one-epoch bf16 full fine-tune at
1.2e-5 over 360,797 rows, followed by two rank-32 LoRA polish runs over
121,460 rows at 1e-4, averaged in weight space. It targets over-deletion,
spoken layout, literal command words, and number formatting across all
four modes. These are public and synthetic examples. This directory
implements the data preparation and training primitives for that approach.
Two-seed weight averaging is a later experiment.
[Current recipe](https://huggingface.co/Infatoshi/phonon-refiner-1.7b/blob/2a2f6ef99da599e7db244905faf7da77ce3755d1/phonon_refiner.json)

The older `ml/AGENTS.md` describes an earlier LFM2.5 research phase. The
released model metadata above records the LFM3 recipes. Several recent
labelling scripts and the training corpus are absent from the public
research checkout. The published metadata provides the recipe, while
our teacher spec and corpus format below are a Hinglish adaptation.
[Research repository](https://github.com/Infatoshi/phonon-research)

## Choose a trainable checkpoint

The previous scaffold incorrectly described the published Phonon
`model.safetensors` as full bf16 weights. The current inference repository
contains an MLX affine-quantized export and a GGUF. Its config still says
`dtype=bfloat16`, so the trainer also checks the quantization metadata
before loading weights. [Published files](https://huggingface.co/Infatoshi/phonon-refiner-1.7b#files)

To continue from Phonon's learned weights, pass its original merged bf16
training checkpoint through `--model /data/checkpoints/phonon-bf16`.
Obtaining that checkpoint remains necessary. A published MLX or GGUF file
cannot be loaded directly by this PyTorch QLoRA trainer.

To recreate the teacher-supervision recipe from the pretrained Instruct
model, explicitly select `--model LiquidAI/LFM3-1.7B`. That starts a new
refiner from the Instruct checkpoint. The default model ID remains Phonon,
and its current export fails preflight with an actionable error. There is
no automatic model substitution.

## Data recipe for Hinglish

Use a mix of these sources, with proportions chosen after evaluating them.

- Independently transcribed public or consented Hindi-English speech paired
  with the actual output of Falco's Hindi-capable ASR. Keep the ASR model,
  revision, speaker/session, dataset split, license, and source URL in each
  source record. Phonon's English Parakeet pipeline needs a Hindi-capable
  recognizer for this corpus.
- Teacher rewrites in Minimal, Casual, Formal, and Prompt modes. The
  teacher sees both ASR and an independent spoken reference. The student
  sees only the ASR transcript and the deployment prompt.
- Correct transcripts that should stay unchanged. These teach restraint,
  including meaningful `matlab`, `yaani`, `like`, names, negation, numbers,
  and literal uses of command words.
- English replay labelled under the same four mode definitions, with
  independent English holdouts to measure forgetting.
- Focused repair examples drawn from observed errors, especially revised
  quantities, negation, identifiers, layout, and Hindi-English boundaries.

The initial script policy is Roman Hinglish. Devanagari portions in ASR
are explicitly transliterated to Roman Hindi. English stays English.
`target_script=devanagari` writes Hindi in Devanagari, and `preserve` keeps
each portion's script. English replay uses Phonon's original prompt.
`config.py` builds the same prompts for preparation, training, and evaluation.

## Export teacher requests and import labels

Run these commands from `ml/research/hinglish_v0`. No script sends data to a
hosted teacher. The export is a chat-completions batch request JSONL that
can be submitted to a teacher you choose or labelled locally.

Create `data/sources.jsonl` with one record per independently transcribed
clip. This is an illustrative schema. Fill in the actual source provenance.
`source_group` identifies the original recording/session, shared by every
clip, ASR variant, or synthetic voice derived from it.

```json
{"id":"clip-001","language":"hi","target_script":"roman","source":"dataset-name","source_group":"dataset-name/session-17","source_url":"source-location","license":"source-license","asr_model":"model-and-revision","raw":"Mujhe API update um shaam tak chahiye","verbatim":"Mujhe API update um shaam tak chahiye","must_keep":["API","shaam"],"category":"code_switching"}
```

The spoken reference should already use the requested target script.
`must_keep` lists exact final spellings, values, or negations that must
survive. Include the final quantity when speech corrects an earlier value.

```bash
python prepare_corpus.py requests --input data/sources.jsonl \
  --teacher-model YOUR_TEACHER_AND_REVISION --out data/teacher-requests.jsonl
```

The teacher returns `{"clean":"...","uncertain":false}`. Import either the
standard batch response or a local annotation record of the following form.
Keep the `custom_id` from the request.

```json
{"custom_id":"request-sha256","label":{"clean":"Mujhe API update shaam tak chahiye.","uncertain":false}}
```

```bash
python prepare_corpus.py import --input data/sources.jsonl \
  --teacher-model YOUR_TEACHER_AND_REVISION --responses data/teacher-results.jsonl \
  --out data/teacher-corpus
```

All requested responses must be present before splitting. Unknown, duplicate,
or stale IDs fail import. Truncated, uncertain, empty, over-deleting,
required-term-dropping, and wrong-script labels are rejected. The default
spoken-reference edit budget is 0.6 normalized word error rate, configurable
with `--max-edit-rate`. Rejections retain a reason in `rejected.jsonl`.
These checks catch mechanical failures. Audit teacher examples for
translation, meaning changes, and unnatural Roman Hindi before a large run.

Sources and shared normalized raw/target text are connected before splitting.
All modes and audio variants of one source stay together. Outputs are
approximately 80/10/10 train/dev/test, with counts, language/mode coverage,
and file SHA-256 values in `manifest.json`. Large sources can change those
proportions. Splitting is stratified by language so English replay also
gets independent holdouts when enough source groups exist. Sparse coverage
is recorded under `missing_languages` in the manifest. Freeze test sources before model selection and retain the
original public dataset's test set exclusively for final evaluation.
Reserve these records with `"split":"test"` in the source file. Explicit
train/dev/test reservations are honored, and a source or duplicate spanning
conflicting reserved splits fails preparation.

## Fast smoke corpus

The template builder runs locally without a model. It generates Roman
Hinglish plus English replay, with 20% unchanged examples by default. It
holds out complete template families and keeps duplicate text together.
These data exercise the pipeline. Real ASR errors and held-out speech are
needed to measure product quality.

```bash
python build_pairs.py --count 4000 --seed 20261124 --out-dir data/smoke
python train_qlora.py --dry-run --train data/smoke/train.jsonl
python eval.py --dry-run --data data/smoke/dev.jsonl
python -m pytest tests --confcutdir=. -q
```

Rebuild datasets from the earlier scaffold because the prompt contract and
split policy changed. The old synthetic WER numbers used a positional
fallback scorer and should be discarded.

## Train

The trainer masks every system/user token and supervises the assistant
completion plus its end token. It verifies the tokenizer's chat-template
boundary, disables thinking, and rejects overlength examples before loading
weights. It audits sibling dev/test files for source or text overlap.
[Completion-only training](https://huggingface.co/docs/trl/sft_trainer#train-on-completion-only)

The QLoRA defaults are rank 16, NF4, batch 1, accumulation 8, two epochs,
maximum length 1024, and gradient checkpointing. Accumulation 16 matches
the original recipe's effective batch of 16 on one GPU. An 8 GB run needs
a short timed smoke test to establish its actual memory use and throughput.
The tested PyPI Transformers 5.20.2 build lacks LFM3 registration.
`requirements-train.txt` pins an upstream source revision that contains it.
That revision requires Python 3.11 or newer. The commands select Python 3.12.
Other package versions are recorded in training metadata after a run.

```bash
uv run --no-project --python 3.12 --with-requirements requirements-train.txt python train_qlora.py \
  --model /data/checkpoints/phonon-bf16 \
  --train data/teacher-corpus/train.jsonl --grad-accum 16 \
  --max-steps 5 --output adapters/smoke
```

For an HF checkpoint, pass `--revision` with its immutable commit. The
trainer records the resolved revision, data hash, package versions, and
hyperparameters. Resume an interrupted run with `--resume-from-checkpoint`.
Reduce batch size or sequence length explicitly after an OOM.

On the larger GPU box, `--full-finetune` enables bf16 full SFT with defaults
of one epoch and 1.2e-5. Profile a few steps first, as `ml/AGENTS.md` requires.
The larger recipe should be compared with QLoRA before adopting it.

## Evaluate base, adapter, and GGUF

`eval.py` computes real Levenshtein WER with consistent Unicode handling,
corpus-weighted WER, damage against raw ASR, exact match, script agreement,
required-term misses, and extra fillers/correction cues relative to the
target. Meaningful `matlab` in a target is allowed. It reports unguarded
model output and deployed output after Phonon's word-count guard, broken
down by language, writing mode, and category.

Run the base and adapter on the exact same dev examples, decoding one row
at a time with thinking off, greedy sampling, and a 1.5x transcript-token
budget plus 32, capped by `--max-new-tokens`.

```bash
uv run --no-project --python 3.12 --with-requirements requirements-train.txt python eval.py \
  --model /data/checkpoints/phonon-bf16 \
  --data data/teacher-corpus/dev.jsonl --out eval/base.jsonl
uv run --no-project --python 3.12 --with-requirements requirements-train.txt python eval.py \
  --model /data/checkpoints/phonon-bf16 --adapter adapters/phonon-hinglish \
  --data data/teacher-corpus/dev.jsonl --baseline eval/base.jsonl --out eval/adapter.jsonl
```

For an exported GGUF or another backend, supply JSONL rows with the exact
`id`, `raw`, `clean`, and an `output` string through `--predictions`.
`--baseline` verifies matching IDs and inputs before comparisons.

Use dev for choices and the frozen test sources for the final report. Check
Hinglish gains alongside English damage, lost negation/names/numbers,
script errors, and unchanged-text damage. Quantize only after a candidate
passes, then re-evaluate its GGUF using the same pairs and guard. No trained
quality or GPU-memory result has been established by the dry runs.

## Export and app integration

Merge a LoRA into the same unquantized checkpoint used for training and
save its tokenizer as well. Preserve the base model config for conversion.
Convert the merged bf16 model with a compatible llama.cpp LFM3 converter,
then evaluate Q8 and the intended Q4 export on the frozen test set. The
original base model's license and Phonon's changes must accompany exports.

For the app, add a model entry in `linux/src/localdictation/ai_download.py`,
and make model prompt selection use `config.system_prompt`'s language,
mode, and script policy. Keep generated data, audio, teacher outputs,
adapters, and exports in the ignored directories under this experiment.
