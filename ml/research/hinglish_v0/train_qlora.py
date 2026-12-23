"""Completion-only LoRA/QLoRA or full SFT for a Hinglish dictation refiner.

Use --model with a trainable HF or local bf16 checkpoint. The published
Phonon inference repository is checked before attempting model loading.
"""
import argparse
import hashlib
import importlib.metadata
import json
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from config import BASE_MODEL, MAX_SEQ_LEN, SEED
from corpus import assert_disjoint, normalize_pair, read_jsonl


def apply_template(tokenizer, messages, add_generation_prompt=False):
    """Use the checkpoint's real chat template and disable thinking."""
    return tokenizer.apply_chat_template(messages, tokenize=False,
                                         add_generation_prompt=add_generation_prompt,
                                         enable_thinking=False)


def tokenize_pair(tokenizer, row, max_seq_len):
    """Mask the prompt, include the assistant's end token, reject truncation."""
    row = normalize_pair(row)
    prefix = apply_template(tokenizer, row["messages"][:2], add_generation_prompt=True)
    full = apply_template(tokenizer, row["messages"])
    prefix_ids = tokenizer(prefix, add_special_tokens=False)["input_ids"]
    input_ids = tokenizer(full, add_special_tokens=False)["input_ids"]
    if input_ids[:len(prefix_ids)] != prefix_ids or len(input_ids) <= len(prefix_ids):
        raise ValueError(f"Chat template has no usable completion boundary in {row['id']}")
    if len(input_ids) > max_seq_len:
        raise ValueError(f"Pair {row['id']} has {len(input_ids)} tokens, above {max_seq_len}; "
                         "split or filter it before training")
    return {"input_ids": input_ids, "attention_mask": [1] * len(input_ids),
            "labels": [-100] * len(prefix_ids) + input_ids[len(prefix_ids):]}


def collator(tokenizer):
    def pad(features):
        import torch

        batch = tokenizer.pad([{k: row[k] for k in ("input_ids", "attention_mask")}
                               for row in features], padding=True, return_tensors="pt")
        length = batch["input_ids"].shape[1]
        batch["labels"] = torch.tensor([row["labels"] + [-100] * (length - len(row["labels"]))
                                       for row in features], dtype=torch.long)
        return batch
    return pad


def check_model_config(config):
    """An MLX affine export cannot be used as a PyTorch bf16 checkpoint."""
    for field in ("quantization", "quantization_config"):
        quant = config.get(field) or {}
        if quant.get("mode") == "affine" or (quant and not quant.get("quant_method")):
            raise ValueError("This checkpoint contains MLX quantized weights. Use the original "
                             "merged bf16 Phonon training checkpoint with --model. To rebuild "
                             "the recipe from LiquidAI/LFM3-1.7B, select that model explicitly.")
        if quant:
            raise ValueError("Select an unquantized training checkpoint; this trainer applies "
                             "its own bitsandbytes QLoRA quantization")


def model_config(model_id, revision=None):
    from transformers import AutoConfig, PreTrainedConfig

    metadata, _unused = PreTrainedConfig.get_config_dict(model_id, revision=revision)
    check_model_config(metadata)
    if metadata.get("model_type") == "lfm3":
        from transformers.models.auto.configuration_auto import CONFIG_MAPPING
        if "lfm3" not in CONFIG_MAPPING:
            raise RuntimeError("Install an LFM3-capable Transformers build. The experiment README "
                               "pins a source revision containing the LFM3 implementation.")
    config = AutoConfig.from_pretrained(model_id, revision=revision)
    return config


def load_tokenizer(model_id, revision=None):
    from transformers import AutoTokenizer

    tokenizer = AutoTokenizer.from_pretrained(model_id, revision=revision)
    if not tokenizer.chat_template:
        raise ValueError("The training checkpoint must supply its chat template")
    tokenizer.padding_side = "right"
    if tokenizer.pad_token_id is None:
        tokenizer.pad_token = tokenizer.eos_token
    return tokenizer


def load_model(model_id, revision=None, full_finetune=False):
    import torch
    from transformers import AutoModelForCausalLM, BitsAndBytesConfig

    config = model_config(model_id, revision)
    dtype = torch.bfloat16 if torch.cuda.is_bf16_supported() else torch.float16
    kwargs = {"config": config, "revision": revision, "dtype": dtype, "device_map": {"": 0}}
    if not full_finetune:
        kwargs["quantization_config"] = BitsAndBytesConfig(
            load_in_4bit=True, bnb_4bit_quant_type="nf4", bnb_4bit_use_double_quant=True,
            bnb_4bit_compute_dtype=dtype)
    return AutoModelForCausalLM.from_pretrained(model_id, **kwargs)


def training_rows(path, heldouts=(), limit=0):
    rows = [normalize_pair(row) for row in read_jsonl(path)]
    if not rows:
        raise ValueError(f"Empty training set {path}")
    ids = [row["id"] for row in rows]
    if len(ids) != len(set(ids)):
        raise ValueError("Training IDs must be unique")
    for holdout in heldouts:
        assert_disjoint(rows, [normalize_pair(row) for row in read_jsonl(holdout)])
    return rows[:limit] if limit else rows


def train(args, rows):
    import torch
    from datasets import Dataset
    from transformers import Trainer, TrainingArguments

    if not torch.cuda.is_available():
        raise ValueError("GPU training requires CUDA")
    started = time.perf_counter()
    # Preflight before downloading weights or allocating GPU memory.
    config = model_config(args.model, args.revision)
    tokenizer = load_tokenizer(args.model, args.revision)
    dataset = Dataset.from_list([tokenize_pair(tokenizer, row, args.max_seq_len) for row in rows])
    model = load_model(args.model, args.revision, args.full_finetune)
    if not args.full_finetune:
        from peft import LoraConfig, TaskType, get_peft_model, prepare_model_for_kbit_training

        model = prepare_model_for_kbit_training(model, use_gradient_checkpointing=True)
        model = get_peft_model(model, LoraConfig(
            r=args.lora_r, lora_alpha=args.lora_r * 2, lora_dropout=0.05,
            bias="none", task_type=TaskType.CAUSAL_LM, target_modules="all-linear"))
    model.config.use_cache = False
    bf16 = torch.cuda.is_bf16_supported()
    training_args = TrainingArguments(
        output_dir=str(args.output / "trainer"), num_train_epochs=args.epochs,
        per_device_train_batch_size=args.batch_size,
        gradient_accumulation_steps=args.grad_accum, learning_rate=args.lr,
        lr_scheduler_type="cosine", warmup_ratio=0.03, bf16=bf16, fp16=not bf16,
        logging_steps=5, save_strategy="epoch", report_to="none",
        gradient_checkpointing=True, gradient_checkpointing_kwargs={"use_reentrant": False},
        optim="adamw_torch" if args.full_finetune else "paged_adamw_8bit", seed=args.seed,
        max_steps=args.max_steps if args.max_steps else -1,
    )
    trainer = Trainer(model=model, args=training_args, train_dataset=dataset,
                      data_collator=collator(tokenizer), processing_class=tokenizer)
    print(f"Prepared {len(rows)} rows in {time.perf_counter() - started:.1f}s; starting training",
          flush=True)
    trainer.train(resume_from_checkpoint=args.resume_from_checkpoint)
    trainer.save_model(str(args.output))
    tokenizer.save_pretrained(args.output)
    meta = {"base": args.model, "revision": args.revision,
            "resolved_revision": getattr(config, "_commit_hash", None),
            "rows": len(rows), "full_finetune": args.full_finetune,
            "completion_only_loss": True, "epochs": args.epochs, "lr": args.lr,
            "lora_r": None if args.full_finetune else args.lora_r,
            "batch_size": args.batch_size, "grad_accum": args.grad_accum,
            "max_seq_len": args.max_seq_len, "seed": args.seed,
            "train_sha256": hashlib.sha256(args.train.read_bytes()).hexdigest(),
            "versions": {name: importlib.metadata.version(name)
                         for name in ("torch", "transformers", "datasets")}}
    if not args.full_finetune:
        meta["versions"]["peft"] = importlib.metadata.version("peft")
    (args.output / "train_meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    print(f"Saved model and training metadata to {args.output}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", default=BASE_MODEL)
    parser.add_argument("--revision")
    parser.add_argument("--train", type=Path, required=True)
    parser.add_argument("--heldout", type=Path, nargs="*", default=[])
    parser.add_argument("--output", type=Path, default=HERE / "adapters/phonon-hinglish")
    parser.add_argument("--full-finetune", action="store_true")
    parser.add_argument("--epochs", type=float)
    parser.add_argument("--lr", type=float)
    parser.add_argument("--lora-r", type=int, default=16)
    parser.add_argument("--max-seq-len", type=int, default=MAX_SEQ_LEN)
    parser.add_argument("--batch-size", type=int, default=1)
    parser.add_argument("--grad-accum", type=int, default=8)
    parser.add_argument("--max-steps", type=int, default=0)
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--seed", type=int, default=SEED)
    parser.add_argument("--resume-from-checkpoint")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    args.epochs = args.epochs if args.epochs is not None else (1.0 if args.full_finetune else 2.0)
    args.lr = args.lr if args.lr is not None else (1.2e-5 if args.full_finetune else 2e-4)
    if min(args.epochs, args.lr, args.lora_r, args.max_seq_len, args.batch_size, args.grad_accum) <= 0:
        parser.error("Training settings must be positive")
    if args.limit < 0 or args.max_steps < 0:
        parser.error("Limit and max-steps cannot be negative")
    # Automatically audit the sibling splits produced by either corpus builder.
    heldouts = args.heldout or [p for name in ("dev.jsonl", "test.jsonl")
                               if (p := args.train.parent / name).exists() and p != args.train]
    rows = training_rows(args.train, heldouts, args.limit)
    if args.dry_run:
        print(f"Validated {len(rows)} rows and {len(heldouts)} holdout files; model={args.model}")
        print("Dry run checks data only. Checkpoint loading and GPU memory are unverified.")
        return 0
    train(args, rows)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
