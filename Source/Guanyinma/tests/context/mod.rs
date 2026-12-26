use super::*;
use guanyinma::bopomofo::BopomofoSyllable;
use std::time::Instant;

fn keys(db: &Connection, word: &str) -> String {
    let q: String = db
        .query_row(
            "SELECT qstring FROM unigrams WHERE current=?1 ORDER BY probability DESC LIMIT 1",
            [word],
            |r| r.get(0),
        )
        .unwrap();
    let mut out = String::new();
    for part in q.as_bytes().chunks_exact(2) {
        let s = BopomofoSyllable::from_query_key(std::str::from_utf8(part).unwrap()).unwrap();
        for c in s.display_text().chars() {
            let i =
                "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙"
                    .chars()
                    .position(|a| a == c)
                    .unwrap();
            out.push(b"1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-6347"[i] as char);
        }
        if !s.has_tone_marker() {
            out.push(' ');
        }
    }
    out
}
fn session(p: &Profile) -> InputSession {
    p.session(
        InputMethod::Smart,
        LearningOptions {
            bigrams: true,
            ..overrides()
        },
    )
}

#[test]
#[ignore = "release benchmark with isolated profile"]
fn context_benchmark() {
    let db =
        Connection::open_with_flags(model(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let p = Profile::new();
    let mut cases = Vec::new();
    let holdout = std::env::var_os("KEYKEY_HOLDOUT").is_some();
    let train = include_str!("cases.txt")
        .lines()
        .filter(|line| line.starts_with("train "));
    let evaluation = if holdout {
        include_str!("holdout.txt")
    } else {
        include_str!("cases.txt")
    };
    for line in train.chain(
        evaluation
            .lines()
            .filter(|line| !line.starts_with("train ")),
    ) {
        let f: Vec<_> = line.split_whitespace().collect();
        let input = f[1..].iter().map(|w| keys(&db, w)).collect::<String>();
        let at = f[1].chars().count();
        if f[0] == "train" {
            let mut s = session(&p);
            type_keys(&mut s, &input);
            open(&mut s, at);
            select_text(&mut s, f[2]);
            key(&mut s, Key::Return);
        } else {
            cases.push((f, input, at));
        }
    }
    let frozen = session(&p).user_data().unwrap();
    let mut times = Vec::new();
    for round in 0..10 {
        for (f, input, at) in &cases {
            let mut s = session(&p);
            let start = Instant::now();
            let snap = type_keys(&mut s, input);
            let choices = open(&mut s, *at).candidates;
            times.push(start.elapsed().as_micros());
            let rank = choices.iter().position(|x| x == f[2]).map_or(0, |i| i + 1);
            let actual = snap
                .composition
                .chars()
                .skip(*at)
                .take(2)
                .collect::<String>();
            if round == 0 {
                println!(
                    "CASE {} {} {} {} {}",
                    f[0],
                    f[1..].concat(),
                    rank,
                    actual == f[2],
                    snap.composition
                );
            }
        }
    }
    assert_eq!(frozen, session(&p).user_data().unwrap());
    times.sort_unstable();
    println!(
        "us p50={} p95={}",
        times[times.len() / 2],
        times[times.len() * 95 / 100]
    );
}

#[test]
fn contextual_phrases_switch_after_restart_and_manual_selection_still_wins() {
    let db =
        Connection::open_with_flags(model(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let p = Profile::new();
    let input = |left: &str, target: &str, right: &str| {
        keys(&db, left) + &keys(&db, target) + &keys(&db, right)
    };
    assert_eq!(keys(&db, "程式"), keys(&db, "城市"));
    for (left, target, right) in [("電腦", "程式", "更新"), ("海邊", "城市", "發展")] {
        let mut s = session(&p);
        type_keys(&mut s, &input(left, target, right));
        open(&mut s, 2);
        select_text(&mut s, target);
        key(&mut s, Key::Return);
    }
    assert!(session(&p).user_data().unwrap().overrides.is_empty());
    for (left, target, right) in [
        ("電腦", "程式", "錯誤"),
        ("海邊", "城市", "觀光"),
        ("設計", "程式", "更新"),
    ] {
        let mut s = session(&p);
        assert!(type_keys(&mut s, &input(left, target, right))
            .composition
            .contains(target));
        assert_eq!(open(&mut s, 2).candidates[0], target);
    }
    let mut s = session(&p);
    type_keys(&mut s, &input("電腦", "程式", "錯誤"));
    open(&mut s, 2);
    assert!(select_text(&mut s, "城市").composition.contains("城市"));
}

#[test]
fn domain_backoff_works_without_personal_history() {
    let db =
        Connection::open_with_flags(model(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let p = Profile::new();
    let mut s = session(&p);
    assert_eq!(keys(&db, "製程"), keys(&db, "製成"));
    let input = keys(&db, "半導體") + &keys(&db, "製程");
    assert_eq!(type_keys(&mut s, &input).composition, "半導體製程");
    assert_eq!(open(&mut s, 3).candidates[0], "製程");
    assert_eq!(select_text(&mut s, "製成").composition, "半導體製成");
}
