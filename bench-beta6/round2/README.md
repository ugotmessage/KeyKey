# Beta 6 第二輪實驗記錄

本分支記錄 668bc71 上的歷史實驗，使用 Beta 5 的預設 Rust 排序，未啟用 corpus-pmi。後續靜態表工作在不同分支。沒有更換 IMK、使用者字庫或安裝檔。仍建議保留原排序，未達發布門檻。

## 驗證設計

ab026db 先凍結 32 句驗證資料，每類 8 句，與舊集無相同整句。hold100 是第一輪已使用的固定回歸，不能再算新盲測。測試透過 InputSession 注音和 Shift 鍵、開候選、手選、Return 及重開 session，逐組使用獨立臨時資料庫。只有未鎖定、原組字等於第一條路徑、分數差小於門檻時才評分。原引擎首選與路徑首位可能不同。候選精確詞長計分，不能把包含正解的長詞算對。

grid.tsv 用驗證集比較 3/5/8 條、差距 0.25/0.5/1、統計權重 0/0.2。優先整句、較少退步、首位、目標、較少呼叫和較小模型輸入。selected 選中 8 條 0.25，但在驗證集 9 次呼叫全部超時，實質等同原引擎。不可據此推薦。q3、q5、q8 都用差距 1、alpha 0.5，只做 MLX Qwen2.5 0.5B 4-bit prefill。stats 僅給相鄰詞 PMI 有界加分，hybrid 合併 q5 和 PMI，兩者都保留原底座。計分時列舉加模型滿 27 ms 便略過，預留 3 ms。不截斷真實耗時。

## 固定集回放

| hold100 | 含正解路徑 | 首位 | 前三 | 整句 | 呼叫 / 超時 |
|---|---:|---:|---:|---:|---:|
| Beta 5 | — |69|89|68|0 / 0|
| q3 |80|76|90|74|57 / 0|
| q5 |86|74|90|72|57 / 13|
| q8 |88|71|89|69|57 / 55|
| hybrid |86|74|90|72|57 / 13|

q3 是舊集上值得研究的速度與品質折衷，但驗證集整句 18 → 17，改對 1、改錯 2。hold24 首位 18/24、整句 18/24。data 冷首位 206/257，學習後 218/257、整句 182/257。131 篇摘句學習後 124 → 123，未達零回歸。單側衝突兩種順序皆維持 14/16，手選 1、2、3 次後各 16/16，反向對照首位 8/16 不變。舊題表現不能用來選門檻。統計融合沒能證明穩定優勢。

## 連續執行實測

live、repeat、stable 直接經 Rust C ABI 和本機 MLX，測 32 + 100 + 24 + 257 句，每組先清空快取。這是另一個較保守的診斷配置：3 條、差距 0.25、限定焦點字有競爭、結果必須在同起點原候選內且跨度以外不變。焦點取測試指定的開窗位置，不是自由輸入預測。初次和重跑分別超時 19/23、20/23。只快取模型分數時，即使首次已回退，重新查詢仍可套用遲到的分數，repeat 測到 7/23 次結果不同。

stable.py 每次新組字清空記憶體，連回退都快取最終決策。按同一快照立即重查，413/413 一致。沒有模擬真實宿主關窗、更新後再開或跨程式切換。23 次實際模型呼叫超時 17 次，另 390 句短路。只修正「我把城市改好了」為「我把程式改好了」。hold100 首位 70、整句 69。驗證集首位 23、整句 18，與底座相同。

- stable 冷載入含框架 2266 ms，首次預熱 67.28 ms，接續三次 17.19、17.31、18.05 ms。Python 行程取樣最高 572.70 MB，不代表純模型或 GPU 用量。
- 413 句按鍵至開窗 p50 / p95 為 17.40 / 25.61 ms，含重排總時間 17.80 / 44.38 ms。23 次實際模型為 34.15 / 41.25 ms；重複決策命中 0.0021 / 0.0055 ms。計時不含建 session、原生繪製和實體鍵盤。這是同步量測，超時僅捨棄結果，不保證 30 ms 內交還控制權。
- 回放的連續推論通常較快。q3 在 hold100 為 18.60 / 19.31 ms，端到端實驗中稀疏呼叫慢得多。主機負載與間隔未控制，不能認定因果。未在 IMK 實機安裝，也未做全文動作驗收。

## 重現

在本目錄使用 Apple Silicon、Python 3.11、Rust 1.99.1 和已快取的 Cargo 依賴。模型準備使用上一層 fetch.sh 的 Qwen 釘選版本，只需 qwen 子目錄。推論時斷網可執行。既有 prefill.jsonl 保存合成資料的逐次分數、時間與 RSS，若要重播原始計時，在 prepare 後以 cp prefill.jsonl "$D/r2/scores.jsonl" 取代 infer 命令。

```bash
D=$(mktemp -d)
mkdir "$D/r2"
python3.11 -m venv "$D/env"
py="$D/env/bin/python"
"$py" -m pip install -r ../requirements.txt
bash ../fetch.sh "$D"
python3 prepare.py "$D/r2"
"$py" -B infer.py "$D/r2" >startup-grid.txt
python3 -B evaluate.py "$D/r2"
(cd ../../Source/Guanyinma && cargo test --locked --offline --no-fail-fast && cargo build --release --locked --offline)
"$py" -B live.py "$D/r2" >startup.txt
"$py" -B repeat.py "$D/r2" >startup-repeat.txt
"$py" -B stable.py "$D/r2" >startup-stable.txt
for name in live repeat stable; do python3 summary.py "$name"; done
```

scores 為各組命中數，coverage 為路徑覆蓋，changes 和 raw 可逐句核對。latency 是分段相加估算，不含 Python PMI 計算。三份 summary 才是連續實測，live 和 repeat 的 cached_ms 僅量分數快取，cache.tsv 另計重複請求。stable 的 cached_ms 含最終決策查詢。各組互有重疊，不應將回歸子組相加。預設 Rust 測試 334 項通過。
