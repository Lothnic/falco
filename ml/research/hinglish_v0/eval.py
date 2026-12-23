"""Score raw, base, adapter, or exported-model predictions on frozen pairs.

Use --predictions with JSONL {id, raw, clean, output} to evaluate a GGUF or
teacher backend, and --baseline with an earlier evaluation output to compare
against a base model on the exact same examples.
"""
import argparse
import json
import re
from collections import Counter
from pathlib import Path

from config import BASE_MODEL
from corpus import contains_term, normalize_pair, output_guard, read_jsonl, text_key, write_jsonl
from train_qlora import apply_template, load_model, load_tokenizer

DEVANAGARI = re.compile(r"[\u0900-\u097F]")
LATIN = re.compile(r"[a-z]", re.IGNORECASE)
FILLER = re.compile(r"\b(?:um|uh|matlab|yaani|arre)\b", re.IGNORECASE)
CUE = re.compile(r"\b(?:no wait|arre nahi|i mean|sorry|actually)\b", re.IGNORECASE)


def words(text):
    return text_key(text or "").split()


def edit_distance(reference, hypothesis):
    """Levenshtein distance, including insertions, deletions and substitutions."""
    previous = list(range(len(hypothesis) + 1))
    for index, token in enumerate(reference, 1):
        current = [index]
        for offset, other in enumerate(hypothesis, 1):
            current.append(min(previous[offset] + 1, current[-1] + 1,
                               previous[offset - 1] + (token != other)))
        previous = current
    return previous[-1]


def wer(reference, hypothesis):
    ref, hyp = words(reference), words(hypothesis)
    return edit_distance(ref, hyp) / max(1, len(ref))


def script_ok(clean, output):
    return all(bool(pattern.search(clean)) == bool(pattern.search(output))
               for pattern in (DEVANAGARI, LATIN))


def excess(pattern, clean, output):
    return bool(Counter(s.casefold() for s in pattern.findall(output)) -
                Counter(s.casefold() for s in pattern.findall(clean)))


def score(row, output):
    clean, raw = row["clean"], row["raw"]
    out_wer, raw_wer = wer(clean, output), wer(clean, raw)
    required = row.get("must_keep", [])
    return {
        "wer": out_wer, "raw_wer": raw_wer,
        "errors": edit_distance(words(clean), words(output)),
        "raw_errors": edit_distance(words(clean), words(raw)),
        "reference_words": len(words(clean)),
        "damage": out_wer > raw_wer,
        "exact": clean.strip() == output.strip(),
        "script_ok": script_ok(clean, output),
        "filler": excess(FILLER, clean, output), "cue": excess(CUE, clean, output),
        "term_misses": sum(not contains_term(output, term) for term in required),
        "required_terms": len(required),
        "unchanged_damage": raw == clean and output != clean,
    }


def generate(tokenizer, model, row, max_new_tokens):
    import torch

    prompt = apply_template(tokenizer, row["messages"][:2], add_generation_prompt=True)
    inputs = tokenizer(prompt, add_special_tokens=False, return_tensors="pt").to(model.device)
    transcript_tokens = len(tokenizer(row["raw"], add_special_tokens=False)["input_ids"])
    cap = min(max_new_tokens, int(1.5 * transcript_tokens) + 32)
    pad_id = tokenizer.pad_token_id
    if pad_id is None:
        pad_id = tokenizer.eos_token_id
    with torch.inference_mode():
        output = model.generate(**inputs, max_new_tokens=cap, do_sample=False,
                                repetition_penalty=1.0, pad_token_id=pad_id)
    return tokenizer.decode(output[0][inputs["input_ids"].shape[1]:],
                            skip_special_tokens=True).strip()


def predictions_for(rows, path):
    predictions = read_jsonl(path)
    by_id = {row["id"]: row for row in predictions}
    if len(by_id) != len(predictions):
        raise ValueError("Duplicate prediction IDs")
    outputs = []
    for row in rows:
        prediction = by_id.get(row["id"])
        if prediction is None or any(prediction.get(k) != row[k] for k in ("raw", "clean")):
            raise ValueError(f"Prediction input/target mismatch for {row['id']}")
        if not isinstance(prediction.get("output"), str):
            raise TypeError(f"Prediction needs an output string for {row['id']}")
        outputs.append(prediction["output"])
    return outputs


def report(rows, outputs, label, baseline=None):
    scored = [score(row, output) for row, output in zip(rows, outputs, strict=True)]
    if not scored:
        return scored
    count = len(scored)
    reference_words = max(1, sum(item["reference_words"] for item in scored))
    stats = {"n": count,
             "wer": sum(item["errors"] for item in scored) / reference_words,
             "raw_wer": sum(item["raw_errors"] for item in scored) / reference_words}
    for metric in ("damage", "exact", "script_ok", "filler", "cue"):
        stats[metric] = sum(item[metric] for item in scored) / count
    stats["unchanged_n"] = sum(row["raw"] == row["clean"] for row in rows)
    stats["unchanged_damage"] = (sum(item["unchanged_damage"] for item in scored) /
                                 max(1, stats["unchanged_n"]))
    stats["term_misses"] = sum(item["term_misses"] for item in scored)
    if baseline is not None:
        baseline_scores = [score(row, output) for row, output in zip(rows, baseline, strict=True)]
        stats["baseline_wer"] = sum(item["errors"] for item in baseline_scores) / reference_words
        stats["worse_than_base"] = sum(a["errors"] > b["errors"] for a, b in
                                       zip(scored, baseline_scores, strict=True)) / count
    print(label + " " + json.dumps(stats, sort_keys=True))
    return scored


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", default=BASE_MODEL)
    parser.add_argument("--revision")
    parser.add_argument("--adapter")
    parser.add_argument("--data", type=Path, required=True)
    parser.add_argument("--predictions", type=Path)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--max-new-tokens", type=int, default=256)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    if args.max_new_tokens <= 0 or args.limit < 0:
        parser.error("Token cap must be positive and limit cannot be negative")
    if args.dry_run and args.predictions:
        parser.error("Choose either raw dry-run or supplied predictions")
    rows = [normalize_pair(row) for row in read_jsonl(args.data)]
    if args.limit:
        rows = rows[:args.limit]
    if not rows or len({row["id"] for row in rows}) != len(rows):
        raise ValueError("Evaluation needs non-empty pairs with unique IDs")
    baseline = predictions_for(rows, args.baseline) if args.baseline else None
    if args.dry_run:
        generated = [row["raw"] for row in rows]
        label = "raw"
    elif args.predictions:
        generated = predictions_for(rows, args.predictions)
        label = "predictions"
    else:
        tokenizer = load_tokenizer(args.model, args.revision)
        model = load_model(args.model, args.revision)
        if args.adapter:
            from peft import PeftModel
            model = PeftModel.from_pretrained(model, args.adapter)
        model.eval()
        generated = [generate(tokenizer, model, row, args.max_new_tokens) for row in rows]
        label = "adapter" if args.adapter else "base"
    guarded = [output_guard(row["raw"], output) for row, output in zip(rows, generated, strict=True)]
    outputs = [output for output, _fallback in guarded]
    report(rows, generated, label + "/unguarded", baseline)
    scored = report(rows, outputs, label + "/guarded", baseline)
    for field in ("language", "mode", "category"):
        for value in sorted({row[field] for row in rows if row.get(field)}):
            indexes = [i for i, row in enumerate(rows) if row.get(field) == value]
            report([rows[i] for i in indexes], [outputs[i] for i in indexes], f"{field}/{value}",
                   [baseline[i] for i in indexes] if baseline is not None else None)
    if args.out:
        write_jsonl(args.out, [{**row, "generated": original, "output": output,
                               "guard_fallback": guarded[i][1], "metrics": metrics,
                               "model": args.model, "revision": args.revision,
                               "adapter": args.adapter}
                              for i, (row, original, output, metrics) in enumerate(
                                  zip(rows, generated, outputs, scored, strict=True))])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
