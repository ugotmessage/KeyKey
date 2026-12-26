# 好打注音語境選字實驗

Mac arm64，原版為 6ec1ba5（PR #1），基準測試提交 564e16e 沒改引擎。下表箭頭右側為 b1e551f（左右讀音投票版）在 Linux x86_64 以 bundled SQLite 重跑的結果；準確率與平台無關，延遲數字仍為原 Mac 量測、未重測。正式 KeyKey.db 未改。只在 Bigram 使用及學習、候選記憶均啟用時改變片語行為。

## 方法與結果

合成短句以標準注音逐鍵進入 Smart InputSession。每個版本從空白暫存庫依序手選 16 次、送出、重開。每筆評估重開 session，不選字，不訓練，驗證結束時比較完整 user snapshot。候選依目標起點開窗，計完整列表 top-1 / top-3。組字另計開窗前目標兩字正確數，其他位置可能有錯。訓練與評估整句不同，鄰詞可重複。支撐僅一種同音雙字詞，兩例目標組字皆 2/2，另計。

36 句用於迭代，不能視為盲測。第一輪只改相鄰詞學習與列表，首選 32/36，組字 33/36。第二輪加入分類回退後凍結引擎，另寫 24 句測試遷移。兩批都屬人工選樣，不能推估一般打字準確率。

| 資料 | n | 首選 | 前三 | 目標組字 |
|---|---:|---:|---:|---:|
| 開發 股票 |10|2→9|8→9|8→10|
| 開發 半導體 |10|1→10|7→10|7→10|
| 開發 日常 |16|2→16|13→16|12→16|
| 開發 合計 |36|5→35|28→35|27→36|
| 保留 股票 |8|2→3|7→7|3→5|
| 保留 半導體 |8|1→4|6→7|3→5|
| 保留 日常 |8|3→4|6→6|4→4|
| 保留 合計 |24|6→11|19→20|10→14|

保留組首選 25.0%→45.8%，前三 79.2%→83.3%，目標組字 41.7%→58.3%。首選退步為公司公事繁忙、利率反映預期、設備計數功能、週末公事很多，其中兩筆公事掉出前三。組字退步為利率反映預期、設備計數功能、勇士報仇計畫。開發組僅投資市場風險首選未中（名次 4，組字正確）；敵人報仇失敗在投票版已修正。半導體製程設計改善，晶圓製程成本仍錯。未調整保留組。

Release 每句從第一鍵到開窗，以微秒計，排除開庫與生成鍵序，含 snapshot，重跑 10 次。開發含支撐 380 次 p50/p95 9288/12949→9439/11936。保留 240 次 10001/13195→10538/18751。保留 p95 增加約 42%，單機單輪有噪音，命中後文時會多走一次圖。這不是單鍵或 IMK 螢幕延遲。

## 重現

在 Source/Guanyinma 執行。以獨立 worktree 取得基準引擎，兩邊用同一測試檔。每行 CASE 依序為組別、預期、名次（0 缺失）、目標組字是否正確、實際整句。

```sh
base=$(mktemp -d)
git worktree add --detach "$base/before" 564e16e
old="$base/before/Source/Guanyinma"
cp tests/context/{mod.rs,holdout.txt} "$old/tests/context/"
for dir in "$old" "$PWD"; do
  (cd "$dir" && cargo test --locked --release --test learning_session context_benchmark -- --ignored --nocapture)
  (cd "$dir" && KEYKEY_HOLDOUT=1 cargo test --locked --release --test learning_session context_benchmark -- --ignored --nocapture)
done
python3 tools/context-domains.py | diff - src/context-domains.tsv
cargo test --locked --test learning_session context::
python3 ../Loaders/OSX-IMK/Tests/run-guanyinma-tests.py --offline
```

## 設計及限制

手動選字優先。歧義多音節詞有上下文時保留原全域偏好，改以左右各最多兩個讀音（不跨標點／literal）為鍵，在同一個 200 筆 Bigram 快取的 !ctx2! 命名空間累積每個選擇的票數；不寫全域偏好、也不寫正向相鄰詞。套用時左右都命中優先於單邊命中，同強度票數過半才採用，前文已達最高分時不覆蓋。舊版 !right: 紀錄仍可讀取（後詞須在第一輪路徑中匹配讀音和文字，且目標仍在過濾後的候選內），但不再新寫。上下文紀錄共用淘汰與重設，可能較早淘汰舊資料。僅利用組字區，不讀主程式文件。無 Bigram 時從分類詞庫衍生的 685 筆同音詞標籤中，若前詞至少兩字且出現在類名，僅一個候選符合且分數差不超過 0.6，沿用原路徑分數替換詞形。這是啟發式規則。組字勝出的多音節詞在對應邊界移到首位。沒有新增 API、資料表或外部服務。

Mac 原生 adapter 測試通過，package 225 項、模型位元組未變。2026-12-26 在 Linux x86_64（bundled SQLite）重跑：cargo test --locked --features bundled-sqlite --no-fail-fast 為 330 通過、0 失敗、1 忽略（benchmark 另跑，開發／保留結果如上表）；C ABI consumer 6,807 項檢查通過、模型位元組未變；cargo fmt --check 與 clippy --all-targets 通過；context-domains.tsv 與產生器輸出一致。先前 smart.rs / walker.rs / c_abi_smoke.c 三處預期「重選已提升首字清空偏好」的舊測試，已改為 PR #1 的保留偏好語意。Xcode IDESimulatorFoundation 找不到 DVTDownloads 符號，完整 App 未建成。未安裝、未切換輸入法、未驗證實際 IMK 視窗、其他平台或 131 篇正式模型驗收。
