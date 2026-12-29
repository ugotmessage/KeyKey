# Beta 6 本機重排實驗｜未達上線門檻

基底 282f216，先在 dafa2bfc14c7a7a26ca814a15e689d90e1f82dc1 單獨凍結 hold100.tsv。人工新題每類 25 句，與 Beta 5 測試無完整重句，人工指定目標位置、讀音，部分詞組及語境與舊題相似。未拿這 100 句新增詞條或調整模型權重。使用 Apple Silicon、macOS 27.3.1、Rust 1.99.1、Python 3.11。全程只使用測試字庫。無私人句子、無生成式問答。

## 結果與選型

| hold100 冷啟動 | 首位 | 前三 | 目標組字 | 整句 |
|---|---:|---:|---:|---:|
| Beta 4 |65|89|75|66|
| Beta 5 |69|89|77|68|
| 雙向統計 PMI |68|89|76|67|
| PMI + MacBERT |69|88|78|69|
| PMI + Qwen |76|90|85|75|
| PMI + 兩者 |72|90|82|74|
| Qwen 加保護的離線重播 |74|90|83|72|

Qwen 相對統計版整句修對 9、改錯 1，包含把「券商提供報價」錯改為「勸商提供報價」。相對 Beta 4 首位 +11 個百分點但未達 85%，整句 +9 個百分點未達 +12。86/100 的正解出現在五條路徑內。14 句光靠重排無法修好。guarded 是額外敏感度分析，若第一條候選不是原組字、或模型加路徑列舉耗時達 27 ms 就保留原排序。此列使用量測時間重播，換台機器可能不同。

- hold24 的 Qwen 首位 18、整句 19，首位未達 20。
- data 的 Qwen 冷首位 196/257、學習後 209/257、學習後整句 174/257，低於 Beta 5 的 204、216、177。原 v5 摘句首位由 124/131 降至 120/131，guarded 124/131。未執行全文動作驗收。
- left0 和 left1 皆由 Beta 5 的 14/16 降至統計版 5/16、Qwen 6/16。16 組 same 均保留手選目標，personal 兩次選擇後 5/5。預設 Rust 全套 334 項通過。實驗 corpus-pmi 有一項原測試失敗，right_context_breaks_an_ambiguous_pair_without_replacing_manual_choices 輸出「城市語法」。未修改契約或加入例外詞條。
- Beta 5 的手工後文表仍是預設，實驗 feature 完全取代該表。統計版仍共用既有詞典、領域與中英邊界訊號，不代表清除所有先驗。extract.py 僅讀專案的 2300 篇去重合成語料與 McBopomofo phrase.occ，按詞典二字詞統計相鄰四字窗，使用折減 PMI。SinicaCorpus 只有說明檔，尚未納入額外外部金融或科技資料。單純用這份統計表取代舊表未通過回歸。
- 建議保留 Qwen 作下一輪實驗，先改善候選覆蓋與分詞，並以新的驗證集校準融合；本次沒有合格的可發布方案。不改現有 IMK 或偏好設定，不內嵌模型，不發安裝包。

## 計分與資源

操作來自真實 InputSession 標準注音、Shift 英文字母、OpenCandidates、選取與 Return。每組臨時資料庫，learn 用 16 句手選一次再逐句重開 session。Rust 對每個位置保留最多五條不同文字的 beam 路徑，屬有界近似，非全圖精確枚舉。保守鎖定含手選或個人偏好的組字。C 介面只預覽，不提交。空 JSON 取候選，傳回依序相同的 texts、scores 與 alpha 才做融合，回傳 winner 索引。0 表示保留原引擎結果，請勿在超時時直接拿 paths[0] 取代原組字。新題有 5 句首路徑與原組字不同。

同批路徑用 MacBERT 將不同 token 位置同時遮罩，固定 16 token，取不同位置的平均 log-prob；不等長或不可用時跳過。Qwen 4-bit MLX 以起始 token 151643 批次 prefill，僅取下一 token 的 log-prob 平均，不 decode。分數減去組內最大值，雙模型取有效者平均，裁切至 [-2,0]，固定 alpha 0.5。僅對低差距或中英混打的非鎖定組字套用。第一名有變動時，將新路徑覆蓋目標的原有候選移到首位，不製造候選。首位與前三要求精確詞長。評測在 Python 重播融合，非實際 IMK；另有 FFI smoke test。

| 本機模型 | 載入 ms | 評分 p50 / p95 ms | 評分後最高取樣 RSS MB | 磁碟 MB |
|---|---:|---:|---:|---:|
| MacBERT FP16 Core ML CPU_AND_NE |4446|33.08 / 37.97|831.05|203.99 + tokenizer|
| Qwen2.5 0.5B MLX 4-bit |1559|20.64 / 29.64|426.44|285.11|

每款 650 次有效計分，含分詞、模型、取回分數，另一次預熱。包含高信心樣本以驗證速度。載入含匯入框架，不含轉檔與預熱。RSS 為 Python 行程取樣，不等於系統峰值或 GPU 分配量。CPU_AND_NE 是允許硬體，未證實 ANE 實際使用率。Qwen 載入預熱後 RSS 488.19 MB，雖符合初選 p95 / RSS，但 p50 超過 15 ms。AB 為兩次獨立執行的時間及 RSS 相加估算。data 普通按鍵加開窗統計版 p50 / p95 為 12.073 / 16.039 ms，另列舉候選 0.149 / 0.194 ms；與模型時間不可直接視為 IMK 端到端。建置與基線有部分重疊，建議獨立重測。

LocalSemanticReranker.swift 是未連入正式 target 的協調器，背景預熱、容量 256 的記憶體 LRU、取消過時結果、閒置 10 分鐘釋放與關閉。模擬慢模型在 27 ms 觸發 watchdog，30 ms 後不接受結果。五次觀察約 27–29 ms，快取均值低於 0.1 ms。主執行緒沒有等待模型，排程仍非即時保證。Swift 測試用替身，不代表完成 MLX 到 IMK 的實機整合。沒有開啟一般使用者設定。Intel、缺模型與其他平台均維持原核心。

## 重現方式

從 bench-beta6 執行，需完整 Git 歷史與 Cargo 快取。模型不入庫，fetch.sh 只在準備階段下載釘選的公開權重與 tokenizer，請先確認來源授權；轉檔使用 weights_only。之後可斷網。初次 MacBERT 轉換因 FP16 遮罩溢位產生 NaN，已改成有限 attention bias 並保留預熱斷言。

```bash
export WORK=$(mktemp -d)
python3.11 -m venv "$WORK/env"
py="$WORK/env/bin/python"
"$py" -m pip install -r requirements.txt
bash fetch.sh "$WORK"
"$py" convert.py "$WORK"
python3 extract.py
bash build.sh b4 b5 pmi
python3 cases.py "$WORK" b4 b5 pmi
"$py" score.py "$WORK" A
"$py" score.py "$WORK" B
python3 report.py "$WORK"
(cd ../Source/Guanyinma && cargo test --offline --locked && cargo build --release --offline --locked)
python3 ffi_test.py ../Source/Guanyinma/target/release/libguanyinma.dylib
swiftc -swift-version 5 -O ../Source/Loaders/OSX-IMK/LocalSemanticReranker.swift CascadeTests.swift -o "$WORK/cascade"
"$WORK/cascade"
(cd ../Source/Guanyinma && cargo test --features corpus-pmi --offline --locked --no-fail-fast)
```

本輪 b4 / b5 使用前次已由相同 SHA 製作的 release 測試執行檔重新跑題。scores.tsv 為命中數，raw.tsv 為逐題輸出，ablation.tsv 相對 PMI，changes.tsv 為名次或句子有變動的配對，coverage.tsv 為五條候選覆蓋，latency.tsv 的 b4/b5/pmi 為輸入加開窗，A/B 為額外評分，0 樣本表示略過。
