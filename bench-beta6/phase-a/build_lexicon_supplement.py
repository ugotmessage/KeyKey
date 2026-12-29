#!/usr/bin/env python3
"""Build a static unigram supplement from the teacher pack and public counts.

Does not read hold100 or any holdout file. Frequency floors keep low-count
homophones inside a bounded gap of the reading leader so they can enter the
candidate beam without automatically winning.
"""
from __future__ import annotations

import sqlite3
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PACK = Path(__file__).resolve().parent / "teacher"
DB = ROOT / "Source/Distributions/Takao/CookedDatabase/KeyKey.db"
BPMF = ROOT / "DataSource/McBopomofo/BPMFMappings.txt"
OUT = ROOT / "Source/Guanyinma/src/lexicon-supplement.tsv"
GAP = 1.2
NEW_WORD_PROB = -6.2

COMPONENTS = {
    "ㄅ": 0x0001, "ㄆ": 0x0002, "ㄇ": 0x0003, "ㄈ": 0x0004, "ㄉ": 0x0005,
    "ㄊ": 0x0006, "ㄋ": 0x0007, "ㄌ": 0x0008, "ㄍ": 0x0009, "ㄎ": 0x000A,
    "ㄏ": 0x000B, "ㄐ": 0x000C, "ㄑ": 0x000D, "ㄒ": 0x000E, "ㄓ": 0x000F,
    "ㄔ": 0x0010, "ㄕ": 0x0011, "ㄖ": 0x0012, "ㄗ": 0x0013, "ㄘ": 0x0014,
    "ㄙ": 0x0015, "ㄧ": 0x0020, "ㄨ": 0x0040, "ㄩ": 0x0060, "ㄚ": 0x0080,
    "ㄛ": 0x0100, "ㄜ": 0x0180, "ㄝ": 0x0200, "ㄞ": 0x0280, "ㄟ": 0x0300,
    "ㄠ": 0x0380, "ㄡ": 0x0400, "ㄢ": 0x0480, "ㄣ": 0x0500, "ㄤ": 0x0580,
    "ㄥ": 0x0600, "ㄦ": 0x0680, "ˊ": 0x0800, "ˇ": 0x1000, "ˋ": 0x1800,
    "˙": 0x2000,
}


def encode_syllable(syllable: str) -> str:
    value = 0
    for character in syllable:
        value |= COMPONENTS[character]
    consonant = value & 0x001F
    middle = ((value & 0x0060) >> 5) * 22
    vowel = ((value & 0x0780) >> 7) * 22 * 4
    tone = ((value & 0x3800) >> 11) * 22 * 4 * 14
    order = consonant + middle + vowel + tone
    return bytes((48 + (order % 79), 48 + (order // 79))).decode("latin1")


def encode_reading(reading: str) -> str:
    return "".join(encode_syllable(part) for part in reading.split())


def teacher_words() -> set[str]:
    words: set[str] = set()
    for line in (PACK / "teacher-followers.tsv").read_text().splitlines():
        key, _, rest = line.partition("\t")
        if len(key) == 2:
            words.add(key)
        for word in rest.split():
            if len(word) == 2:
                words.add(word)
    for line in (PACK / "teacher-terms.tsv").read_text().splitlines():
        _, _, rest = line.partition("\t")
        for word in rest.split():
            if len(word) == 2 and all("\u4e00" <= ch <= "\u9fff" for ch in word):
                words.add(word)
    for line in (PACK / "homophone-audit.tsv").read_text().splitlines()[1:]:
        group = line.split("\t", 1)[0]
        words.update(part for part in group.split("_") if len(part) == 2)
    return words


def bpmf_readings() -> dict[str, list[str]]:
    readings: dict[str, list[str]] = {}
    for line in BPMF.read_text().splitlines():
        parts = line.split()
        if len(parts) >= 2:
            readings.setdefault(parts[0], []).append(" ".join(parts[1:]))
    return readings


def main() -> None:
    db = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)
    by_word: dict[str, list[tuple[str, float, float]]] = {}
    by_query: dict[str, list[tuple[str, float]]] = {}
    for query, word, prob, backoff in db.execute(
        "select qstring, current, probability, backoff from unigrams"
    ):
        by_word.setdefault(word, []).append((query, prob, backoff))
        by_query.setdefault(query, []).append((word, prob))
    readings = bpmf_readings()
    char_queries: dict[str, list[str]] = {}
    for word, rows in by_word.items():
        if len(word) == 1:
            char_queries[word] = [query for query, _, _ in rows]

    rows_out: list[tuple[str, str, float, float, str]] = []
    skipped: list[str] = []
    for word in sorted(teacher_words()):
        existing = by_word.get(word, [])
        if existing:
            for query, prob, backoff in existing:
                leader = max(score for _, score in by_query.get(query, [(word, prob)]))
                floor = leader - GAP
                if prob < floor:
                    rows_out.append((query, word, floor, backoff, "floor"))
            continue
        encoded: list[str] = []
        if word in readings:
            encoded = [encode_reading(item) for item in readings[word]]
        elif all(len(char_queries.get(ch, [])) == 1 for ch in word):
            encoded = ["".join(char_queries[ch][0] for ch in word)]
        if not encoded:
            skipped.append(word)
            continue
        for query in encoded:
            rows_out.append((query, word, NEW_WORD_PROB, 0.0, "missing"))

    OUT.write_text(
        "".join(
            f"{query}\t{word}\t{prob:.6f}\t{backoff:.6f}\t{reason}\n"
            for query, word, prob, backoff, reason in rows_out
        )
    )
    print(f"wrote {len(rows_out)} rows to {OUT}")
    print("missing", sum(1 for row in rows_out if row[4] == "missing"))
    print("floor", sum(1 for row in rows_out if row[4] == "floor"))
    if skipped:
        print("skipped", " ".join(skipped))


if __name__ == "__main__":
    main()
