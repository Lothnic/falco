import json

import pytest
from config import WRITING_MODES
from corpus import contains_term, normalize_pair, output_guard, write_corpus
from eval import predictions_for, score, wer, words
from prepare_corpus import import_labels, requests
from train_qlora import check_model_config, tokenize_pair, training_rows


def pair(index, **fields):
    return {"id": f"pair-{index}", "raw": f"Please check item {index}",
            "clean": f"Please check item {index}.", "language": "en",
            "source_group": f"recording-{index}", **fields}


def test_source_and_text_variants_stay_in_one_split(tmp_path):
    rows = [pair(i) for i in range(12)]
    rows.append(pair("voice-2", source_group="recording-0"))
    rows.append(pair("duplicate", clean=rows[0]["clean"].upper()))
    manifest = write_corpus(rows, tmp_path)
    memberships = {}
    for name in ("train", "dev", "test"):
        part = [json.loads(line) for line in (tmp_path / f"{name}.jsonl").read_text().splitlines()]
        memberships.update({row["id"]: name for row in part})
        assert manifest["splits"][name]["rows"] == len(part)
    assert memberships["pair-0"] == memberships["pair-voice-2"] == memberships["pair-duplicate"]
    reversed_dir = tmp_path / "reversed"
    write_corpus(list(reversed(rows)), reversed_dir)
    for name in ("train", "dev", "test"):
        ids = {json.loads(line)["id"] for line in
               (reversed_dir / f"{name}.jsonl").read_text().splitlines()}
        assert ids == {key for key, value in memberships.items() if value == name}


def test_training_refuses_heldout_overlap_and_prompt_mismatch(tmp_path):
    row = normalize_pair(pair(0))
    train = tmp_path / "train.jsonl"
    holdout = tmp_path / "dev.jsonl"
    train.write_text(json.dumps(row) + "\n")
    holdout.write_text(json.dumps(pair(1, source_group=row["source_group"])) + "\n")
    with pytest.raises(ValueError, match="overlap"):
        training_rows(train, [holdout])
    row["messages"][2]["content"] = "Something unrelated"
    with pytest.raises(ValueError, match="mismatch"):
        normalize_pair(row)


def test_original_dataset_test_split_is_reserved(tmp_path):
    rows = [pair(i) for i in range(10)]
    rows[0]["split"] = "test"
    write_corpus(rows, tmp_path)
    test_ids = {json.loads(line)["id"] for line in (tmp_path / "test.jsonl").read_text().splitlines()}
    assert rows[0]["id"] in test_ids
    rows[1].update(clean=rows[0]["clean"], split="train")
    with pytest.raises(ValueError, match="reserved"):
        write_corpus(rows, tmp_path / "conflict")


def test_english_replay_has_independent_holdouts(tmp_path):
    rows = [pair(i) for i in range(10)]
    rows += [pair(f"hi-{i}", language="hi") for i in range(10)]
    manifest = write_corpus(rows, tmp_path)
    for part in manifest["splits"].values():
        assert set(part["languages"]) == {"hi", "en"}
        assert part["missing_languages"] == []


def source():
    return {"id": "clip-1", "language": "hi", "raw": "Mera matlab API se hai.",
            "verbatim": "Mera matlab API se hai.", "source_group": "public-talk-1",
            "source": "public-audio", "license": "CC-BY-4.0", "must_keep": ["API", "matlab"]}


def test_teacher_preserves_meaningful_hindi_and_groups_modes():
    row = source()
    modes = list(WRITING_MODES)
    jobs = requests([row], "teacher-revision-1", modes)
    labels = [{"custom_id": job["custom_id"],
               "label": {"clean": row["verbatim"], "uncertain": False}} for job in jobs]
    accepted, rejected = import_labels([row], labels, "teacher-revision-1", modes)
    assert len(accepted) == 4 and rejected == []
    assert len({r["source_group"] for r in accepted}) == 1
    for output in accepted:
        assert "matlab" in output["clean"]
        assert "spoken_reference" not in output["messages"][1]["content"]
        assert f"Writing mode: {output['mode']}" in output["messages"][0]["content"]


def test_teacher_rejects_missing_required_content_and_stale_responses():
    row = source()
    job = requests([row], "teacher-1", ["minimal"])[0]
    label = {"custom_id": job["custom_id"],
             "label": {"clean": "Mera API se hai.", "uncertain": False}}
    accepted, rejected = import_labels([row], [label], "teacher-1", ["minimal"])
    assert accepted == [] and "required" in rejected[0]["reason"]
    changed_source = {**row, "raw": "A different transcript"}
    with pytest.raises(ValueError, match="stale"):
        import_labels([changed_source], [label], "teacher-1", ["minimal"])
    with pytest.raises(ValueError, match="stale"):
        import_labels([row], [label], "teacher-2", ["minimal"])
    with pytest.raises(ValueError, match="Missing"):
        import_labels([row], [], "teacher-1", ["minimal"])


def test_truncated_teacher_result_is_rejected():
    row = source()
    job = requests([row], "teacher-1", ["minimal"])[0]
    result = {"custom_id": job["custom_id"], "response": {"status_code": 200, "body": {
        "choices": [{"finish_reason": "length", "message": {"content": "{}"}}]}}}
    accepted, rejected = import_labels([row], [result], "teacher-1", ["minimal"])
    assert not accepted
    assert "truncated" in rejected[0]["reason"]


def test_wer_is_an_edit_distance_and_retains_devanagari_marks():
    assert wer("a b c", "a extra b c") == pytest.approx(1 / 3)
    assert wer("a", "x y z") == 3
    assert wer("", "x y") == 2
    assert words("हिंदी नहीं") == ["हिंदी", "नहीं"]
    assert wer("हिंदी नहीं", "हिंदी") == 0.5
    row = pair(1, raw="Mera matlab API se hai.", clean="Mera matlab API se hai.")
    assert not score(row, row["clean"])["filler"]
    assert not score(row, row["clean"])["damage"]
    assert score(row, "Mera API se hai.")["damage"]
    assert output_guard("one two", "")[1]
    assert contains_term("Use API version 2.5.", "2.5")
    assert not contains_term("Use API version 2,5.", "2.5")
    assert not contains_term("Use api version 2.5.", "API")


class Tokenizer:
    def apply_chat_template(self, messages, tokenize, add_generation_prompt, enable_thinking):
        assert not tokenize and not enable_thinking
        result = "".join(f"<{m['role']}>{m['content']}<end>" for m in messages)
        return result + ("<assistant>" if add_generation_prompt else "")

    def __call__(self, text, add_special_tokens):
        assert not add_special_tokens
        return {"input_ids": [ord(c) for c in text]}


def test_loss_masks_all_prompt_tokens_and_keeps_the_entire_completion():
    row = pair(1)
    tokenizer = Tokenizer()
    tokenized = tokenize_pair(tokenizer, row, 2048)
    labels = tokenized["labels"]
    answer_ids = [token for token in labels if token != -100]
    assert "".join(chr(token) for token in answer_ids) == row["clean"] + "<end>"
    assert labels.count(-100) > len(answer_ids)
    with pytest.raises(ValueError, match="above"):
        tokenize_pair(tokenizer, row, 8)


def test_mlx_export_is_detected_even_when_config_claims_bfloat16():
    with pytest.raises(ValueError, match="MLX"):
        check_model_config({"dtype": "bfloat16", "quantization": {"mode": "affine", "bits": 4}})
    check_model_config({"dtype": "bfloat16", "model_type": "lfm3"})


def test_prediction_comparison_requires_the_same_inputs(tmp_path):
    row = pair(1)
    file = tmp_path / "baseline.jsonl"
    file.write_text(json.dumps({**row, "output": row["clean"]}) + "\n")
    assert predictions_for([row], file) == [row["clean"]]
    with pytest.raises(ValueError, match="mismatch"):
        predictions_for([pair(1, raw="Changed")], file)
