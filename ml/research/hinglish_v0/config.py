"""Prompt contract and defaults shared by Hinglish data, training and evaluation."""
from pathlib import Path

HERE = Path(__file__).resolve().parent
DATA = HERE / "data"
BASE_MODEL = "Infatoshi/phonon-refiner-1.7b"
SEED = 20261124
MAX_SEQ_LEN = 1024

# Phonon's released recipe uses these exact four writing-mode lines.
WRITING_MODES = {
    "minimal": "notes and documents",
    "casual": "a chat message",
    "formal": "an email or document",
    "prompt": "an instruction to an AI assistant",
}
INSTRUCTION = (
    "Rewrite the raw dictation transcript into the exact text the speaker intended. "
    "Fix recognition errors and technical terms, keep the speaker's wording and casing style, "
    "do not add or drop content."
)


def system_prompt(language="hi", mode="minimal", target_script="roman"):
    prompt = f"{INSTRUCTION}\nWriting mode: {mode} ({WRITING_MODES[mode]})."
    if language == "en":
        return prompt
    policies = {
        "roman": "Write the Hindi portions in Roman letters, including Hindi recognized in "
                 "Devanagari. Keep English words in English. Never translate or paraphrase.",
        "devanagari": "Write the Hindi portions in Devanagari. Keep English words in English. "
                      "Never translate or paraphrase.",
        "preserve": "Keep the language and script of each portion. Never translate or transliterate.",
    }
    return prompt + "\nThe speaker may mix Hindi and English. " + policies[target_script]


def chat_messages(raw, clean=None, *, language="hi", mode="minimal", target_script="roman"):
    messages = [
        {"role": "system", "content": system_prompt(language, mode, target_script)},
        {"role": "user", "content": raw},
    ]
    if clean is not None:
        messages.append({"role": "assistant", "content": clean})
    return messages


# Kept for callers of the original scaffold.
SYSTEM = system_prompt()
