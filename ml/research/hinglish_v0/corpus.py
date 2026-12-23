"""Validate pairs and keep related sources and duplicate text in one split."""
import hashlib
import json
import random
import re
import unicodedata
from collections import Counter, defaultdict
from pathlib import Path

from config import SEED, WRITING_MODES, chat_messages


def read_jsonl(path):
    with Path(path).open(encoding="utf-8") as handle:
        return [json.loads(line) for line in handle if line.strip()]


def write_jsonl(path, rows):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        for row in rows:
            handle.write(json.dumps(row, ensure_ascii=False) + "\n")


def text_key(text):
    # \w excludes Devanagari combining marks. Keep them when matching text.
    normalized = unicodedata.normalize("NFC", text).casefold()
    return " ".join("".join(c if c.isalnum() or unicodedata.category(c).startswith("M")
                            else " " for c in normalized).split())


def fingerprint(value):
    return hashlib.sha256(value.encode("utf-8")).hexdigest()


def contains_term(text, term):
    """Check a required spelling, including its case and internal punctuation."""
    text = " ".join(unicodedata.normalize("NFC", text).split())
    term = " ".join(unicodedata.normalize("NFC", term).split())
    return re.search(r"(?<!\w)" + re.escape(term) + r"(?!\w)", text) is not None


def normalize_pair(row):
    result = dict(row)
    for key in ("id", "raw", "clean"):
        if not isinstance(result.get(key), str) or not result[key].strip():
            raise ValueError(f"A pair needs a non-empty {key}")
    language = result.get("language", "hi")
    mode = result.get("mode", "minimal")
    script = result.get("target_script", "roman" if language == "hi" else "preserve")
    if language not in ("hi", "en") or mode not in WRITING_MODES:
        raise ValueError(f"Invalid language or writing mode in {result['id']}")
    if script not in ("roman", "devanagari", "preserve"):
        raise ValueError(f"Invalid target script in {result['id']}")
    if result.get("split") not in (None, "train", "dev", "test"):
        raise ValueError(f"Invalid reserved split in {result['id']}")
    if script == "roman" and re.search(r"[\u0900-\u097f]", result["clean"]):
        raise ValueError(f"Roman target contains Devanagari in {result['id']}")
    if script == "devanagari" and not re.search(r"[\u0900-\u097f]", result["clean"]):
        raise ValueError(f"Devanagari target has no Devanagari in {result['id']}")
    if script == "preserve":
        for pattern in (r"[\u0900-\u097f]", r"[a-zA-Z]"):
            if bool(re.search(pattern, result["raw"])) != bool(re.search(pattern, result["clean"])):
                raise ValueError(f"Target changed the source script in {result['id']}")
    required = result.get("must_keep", [])
    if not isinstance(required, list) or any(not isinstance(term, str) or not text_key(term)
                                             for term in required):
        raise ValueError(f"Required terms must be a list of non-empty strings in {result['id']}")
    messages = chat_messages(result["raw"], result["clean"], language=language,
                             mode=mode, target_script=script)
    if "messages" in result and result["messages"] != messages:
        raise ValueError(f"Prompt/target mismatch in {result['id']}; rebuild this dataset")
    result.update(language=language, mode=mode, target_script=script, messages=messages)
    return result


def output_guard(raw, output):
    """The deployment word-count guard, applied after generation."""
    before, after = len(raw.split()), len(output.split())
    if not output.strip() or after > 2 * before or (before > 8 and after < 0.4 * before):
        return raw, True
    return output, False


def split_keys(row):
    keys = {"id:" + row["id"]}
    if row.get("source_group"):
        keys.add("source:" + row["source_group"])
    for field in ("raw", "clean"):
        key = text_key(row[field])
        if key:
            keys.add("text:" + key)
    return keys


def assert_disjoint(train, heldout):
    train_keys = {key for row in train for key in split_keys(row)}
    if any(train_keys.intersection(split_keys(row)) for row in heldout):
        raise ValueError("Training and holdout overlap by ID, source group, or normalized text")


def split_rows(rows, seed=SEED):
    """Connect sources AND shared transcripts before choosing train/dev/test."""
    rows = [normalize_pair(row) for row in rows]
    ids = [row["id"] for row in rows]
    if len(ids) != len(set(ids)):
        raise ValueError("Duplicate pair IDs")
    parents = list(range(len(rows)))

    def root(index):
        while parents[index] != index:
            parents[index] = parents[parents[index]]
            index = parents[index]
        return index

    owners = {}
    for index, row in enumerate(rows):
        for key in split_keys(row):
            if key in owners:
                parents[root(index)] = root(owners[key])
            owners[key] = index
    groups = defaultdict(list)
    for index, row in enumerate(rows):
        groups[root(index)].append(row)
    if len(groups) < 3:
        raise ValueError("Need at least three independent source/text groups for train/dev/test")
    # Sort before shuffling so input order does not affect split membership.
    grouped = sorted(groups.values(), key=lambda group: min(row["id"] for row in group))
    parts = {"train": [], "dev": [], "test": []}
    strata = defaultdict(list)
    for group in grouped:
        languages = tuple(sorted({row["language"] for row in group}))
        strata[languages].append(group)
    rng = random.Random(seed)
    for languages, stratum in sorted(strata.items()):
        buckets = {"train": [], "dev": [], "test": []}
        automatic = []
        for group in stratum:
            reserved = {row["split"] for row in group if row.get("split")}
            if len(reserved) > 1:
                raise ValueError("Source or duplicate text crosses reserved dataset splits")
            if reserved:
                buckets[reserved.pop()].extend(group)
            else:
                automatic.append(group)
        rng.shuffle(automatic)
        target = max(1, round(sum(len(group) for group in stratum) * 0.1))
        for index, group in enumerate(automatic):
            remaining = len(automatic) - index
            missing = [name for name in ("test", "dev", "train") if not buckets[name]]
            if len(stratum) < 3:
                part = "train"
            elif missing and len(missing) >= remaining:
                part = missing[0]
            elif len(buckets["test"]) < target:
                part = "test"
            elif len(buckets["dev"]) < target:
                part = "dev"
            else:
                part = "train"
            buckets[part].extend(group)
        for name, part in buckets.items():
            parts[name].extend(part)
    # Large sources must stay whole, even if they exhaust the nominal 10%.
    if not all(parts.values()):
        raise ValueError("Source groups cannot fill three splits; add independent sources")
    for name, part in parts.items():
        for row in part:
            row["split"] = name
    assert_disjoint(parts["train"], parts["dev"] + parts["test"])
    assert_disjoint(parts["dev"], parts["test"])
    return rows, parts


def write_corpus(rows, out_dir, seed=SEED):
    rows, parts = split_rows(rows, seed)
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    write_jsonl(out_dir / "all.jsonl", rows)
    for name, part in parts.items():
        write_jsonl(out_dir / f"{name}.jsonl", part)
    manifest = {
        "seed": seed,
        "split_policy": "source/text components stratified by language; about 80/10/10",
        "splits": {},
    }
    for name, part in parts.items():
        path = out_dir / f"{name}.jsonl"
        manifest["splits"][name] = {
            "rows": len(part), "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            "languages": dict(Counter(row["language"] for row in part)),
            "modes": dict(Counter(row["mode"] for row in part)),
            "unchanged": sum(row["raw"] == row["clean"] for row in part),
            "missing_languages": sorted({row["language"] for row in rows} -
                                        {row["language"] for row in part}),
        }
    (out_dir / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    return manifest
