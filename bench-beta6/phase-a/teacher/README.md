# KeyKey Beta 6 Offline Teacher Collocation Pack

> **生成老師模型**：Antigravity (`Gemini 4 Neon High`)  
> **日期**：2026-12-29  
> **嚴格盲測聲明**：本資料包建置全程**完全未下載、未讀取、未參考** `bench-beta6/hold100.tsv` 或任何盲測題；所有條目皆依台灣繁體中文語感與 KeyKey 自身詞典 `DataSource/McBopomofo/BPMFMappings.txt` 自動驗證產出。

---

## 1. 檔案清單（全數對齊 `Source/Guanyinma/src/` 現有格式）

| 檔案 | 對應 KeyKey 目標檔 | 筆數 / 規模 | 說明 |
|---|---|---:|---|
| `teacher-followers.tsv` | `Source/Guanyinma/src/context-followers.tsv` | **188 詞（5,426 組後文搭配）** | 由原本 13 詞擴充至 **85 組台灣高頻同音詞（188 詞）**；全部 100% 驗證為 `BPMFMappings.txt` 的 2 字詞，且自動剔除同音組內重疊衝突（符合 `walker.rs` `span == 2` + unique-hit 規則） |
| `teacher-terms.tsv` | `Source/Guanyinma/src/context-terms.tsv` | **92 列** | 由原本 18 列擴充，涵蓋財經（ETF/EPS/KD/MACD/RSI/IPO/CPI/FED/VIX…）、半導體（AI/GPU/HBM/DRAM/PCB/IC/EDA…）、軟體（API/SQL/JSON/SSH/GIT/LLM/RAG…）與高頻台灣前導詞 |
| `teacher-pmi-supplement.tsv` | `Source/Guanyinma/src/context-pmi.tsv` | **11,669 組雙向搭配** | `left_2char\tright_2char\tscore` 格式（前文 5.0 / 後文 5.2），可直接合併或以較高權重覆寫 `context-pmi.tsv` 中同音衝突對的雙向分數 |
| `teacher-domains-tw.tsv` | `Source/Guanyinma/src/context-domains.tsv` | **2,902 詞** | 乾淨台灣繁中領域詞表（財經投資／半導體硬體／軟體開發／法律合約／醫療健康／交通旅遊／校園考試／台灣政治等），無中國／港澳詞條污染 |
| `homophone-audit.tsv` | 審計紀錄 | **85 組** | 80 組精確注音同音詞 ＋ 5 組高混淆近音詞（體質/體制、淨值/禁止/靜止、獲利/活力/火力、終端/中斷、實例/實力/勢力/視力）之詞頻與搭配數審計 |
| `build_and_validate_teacher_pack.py` | 可重現建置腳本 | — | 可隨時擴充新同音組並重跑驗證（自動檢查 `BPMFMappings.txt` 2 字詞存在性與組內零衝突） |
| `manifest.json` | 統計摘要 | — | 精確統計與剔除紀錄 |

---

## 2. 品質保證與台灣繁中防偏誤檢查

1. **零簡中偏誤**：針對 Qwen 0.5B 曾出錯的「權利保障 vs 權力鬥爭」、「製程參數 vs 製成零件」、「程式語法 vs 城市歷史」、「市場行情 vs 試場座位」、「公視新聞 vs 公式推導」、「反應速度 vs 反映問題」等 85 組全面以台灣繁中用語手工審核。
2. **嚴格對齊 `walker.rs` 解析契約**：
   - `context-followers.tsv` 僅匹配 `node.span == 2 && next.span == 2` 且組內唯一命中，因此腳本自動剔除了所有非 2 字詞／OOV（212 個後文、254 個前文）與同音組內重疊詞（268 個後文衝突、241 個前文衝突）。
   - `context-pmi.tsv` 採 `left_2char\tright_2char\tscore` 雙向查表，涵蓋前文＋後文共 11,669 條精準搭配。
3. **不拆長詞、不覆寫手選**：本資料包僅提供靜態表，保留 `walker.rs` 既有的長詞保護與 `overridden` 手選優先規則。

---

## 3. 給 KeyKey 開發 Agent 的接手步驟

1. **先補 `k=3` 候選覆蓋**（針對詞典／詞頻導致正解掉出 Top-3 的基礎缺口，例如 `試場(13)`、`製程(72)`、`淨值(27)` 等低歷史詞頻但現代高頻詞，建議從台灣公開語料補齊詞頻基線）。
2. **依序做消融實測（先在凍結的 32 句驗證集調權重，最後才重播 `hold100` 一次盲測）**：
   - Ablation 1：僅將 `teacher-followers.tsv` 套入 `context-followers.tsv` + `teacher-terms.tsv` 套入 `context-terms.tsv`
   - Ablation 2：再把 `teacher-pmi-supplement.tsv` 併入 `context-pmi.tsv`（請在 32 句驗證集上微調 supplement 分數縮放係數，例如 `3.5 / 4.5 / 5.2`，避免壓過明確高頻詞或破壞 131 篇回歸）
   - Ablation 3：進入【階段 B】純 Rust 本機學習升級（Skip-bigram + 負向微調 + Session Cache LM + macOS 分 App 情境權重）
3. **回歸檢查**：確認 `data/v5` 131 篇零回歸（`>= 124/131`）、手選記憶 `16/16` 不變、p50 `<= 13 ms`、零額外記憶體負擔。
