"""Emit category evidence only for ambiguous dictionary words. No model writes."""
import sqlite3
from collections import defaultdict
from pathlib import Path

core = Path(__file__).resolve().parents[1]
model = core.parent / "Distributions/Takao/CookedDatabase/KeyKey.db"
db = sqlite3.connect(model.as_uri() + "?mode=ro", uri=True)
ambiguous = {r[0] for r in db.execute("""
    SELECT DISTINCT current FROM unigrams WHERE length(current)>=2 AND qstring IN
    (SELECT qstring FROM unigrams GROUP BY qstring HAVING count(DISTINCT current)>1)
""")}
categories = defaultdict(set)
for source in (core.parents[1] / "DataSource/chichi77Collection").glob("phrase.*.tsv"):
    for line in source.read_text(encoding="utf8").splitlines()[1:]:
        fields = line.split("\t")
        if len(fields) == 4 and fields[0] in ambiguous and fields[3]:
            categories[fields[0]].add(fields[3])
for word, labels in sorted(categories.items()):
    print(word, *sorted(labels), sep="\t")
