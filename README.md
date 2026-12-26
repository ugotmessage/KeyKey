# 好好打注音

只是想好好打字而已，所以改了一下。

## 桌面測試版 2.0.0-beta1

[GitHub Releases](https://github.com/ugotmessage/KeyKey/releases) 提供已通過驗收的檔案。若尚未列出平台安裝檔，代表仍在驗證中。請核對 SHA-256，升級前先備份詞庫。

| 平台 | 安裝說明 | 適用環境 |
|---|---|---|
| [macOS 下載](https://github.com/ugotmessage/KeyKey/releases) | [安裝指南](MACOS_INSTALL.md) | Apple Silicon，macOS 15 以上 |
| [Windows 下載](https://github.com/ugotmessage/KeyKey/releases) | [安裝指南](WINDOWS_INSTALL.md) | x64，需通過簽章驗證 |
| [Linux 下載](https://github.com/ugotmessage/KeyKey/releases) | [安裝指南](LINUX_INSTALL.md) | Ubuntu 24.04 amd64，Fcitx 5 |

![macOS 測試版深色設定與候選字預覽](docs/haohao-macos-beta.png)

macOS 新增手動深淺外觀與四款主題。各平台沿用原生介面，功能與設定位置可能不同。
Windows 目前請手動查看此專案的 Releases，不使用上游更新站。

[建置指南](BUILDING.md) · [更新紀錄](CHANGELOG.md) · [授權說明](LICENSING.md) · [第三方聲明](THIRD-PARTY-NOTICES.md)

本專案衍生自 [polobread/KeyKey](https://github.com/polobread/KeyKey)，基於 Yahoo! KeyKey 與 OpenVanilla。與 Yahoo 無隸屬關係。

## Guanyinma：六平台共用核心

1.5.0 改採 **Guanyinma（觀音嬤）** 作為唯一的輸入核心。名稱取自臺語對觀世音菩薩的親切稱呼「觀音嬤」，Guanyinma 是這個稱呼的專案拼寫。

取名「觀音嬤」，也借用觀音菩薩慈悲照顧眾生的形象。我們希望這套共用核心也能照顧不同平台與裝置，讓大家無論使用哪個平台，都能穩定、順暢地輸入中文。命名靈感參考[艋舺龍山寺官網〈認識奉祀神祇〉](https://www.lungshan.org.tw/tw/02_1_1_gods.php)。

過去 macOS／Windows 的好打注音採用 **Manjusri（文殊菩薩）** 核心，目前已由 Guanyinma 接替。1.5.0 不再內建 Manjusri 或各平台原有的舊輸入引擎。

Guanyinma 以 Rust 實作，讓 Windows、macOS、iOS、Android、Linux 與 FreeBSD 共用好打注音、傳統注音、倉頡與簡易的輸入邏輯、候選排序及學習機制。各平台保留適合自己的原生介面、鍵盤與文字輸入接合。

共用單一核心後，演算法修正與新能力可以集中維護、測試，再由各平台接入，減少重複實作與維護成本，也讓各平台更容易補齊功能、持續擴充。介面、設定與可用功能仍依各平台系統能力而異，詳見[跨平台功能與設定支援表](docs/CROSS_PLATFORM_SETTINGS_ROADMAP.md)。

技術細節見 [Guanyinma 核心文件](Source/Guanyinma/README.md)。

## 開發與提交

如果用起來有哪裡不順手，或有想保留的輸入習慣，歡迎告訴我。因為個人時間有限，
目前暫時不接受外部 PR；問題回報與資料授權的說明放在[參與說明](CONTRIBUTING.md)。

維護者與協助開發的 agent 修改程式、文件與 CI 時，都在工作分支 commit 和 push，
再建立 PR，由維護者親自 review 和 merge 到 `master`。Agent 不得自行合併或啟用自動合併，
也不要直接在 `master` commit 或 push。
同步最新主分支可在工作分支執行 `git pull --no-rebase origin master`；提交前保留既有修改，
檢查差異並完成與變更相關的驗證。發布另保留變更審查與人工核准；
詳細規則見 [AGENTS.md](AGENTS.md) 與 [Code signing policy](CODE_SIGNING_POLICY.md)。

## 文件

- [1.5.0 共用核心遷移](docs/CROSS_PLATFORM_V1_5_0_RELEASE.md)：Guanyinma 發布主軸、升級資料界線與六平台交付條件
- [跨平台輸入法設定支援表與 Roadmap](docs/CROSS_PLATFORM_SETTINGS_ROADMAP.md)：七種平台／鍵盤情境、功能缺口與開發日期
- [macOS 圖文安裝與使用指南](MACOS_INSTALL.md)：首次安裝、日常選字、符號與偏好設定
- [macOS App Store Connect 上架可行性與發行計畫](docs/MACOS_APP_STORE_PLAN.md)：Apple
  現行政策阻礙、第三方輸入法經驗、商店外發行改善與未來上架 gate
- [功能圖解與索引](docs/WINDOWS_FEATURE_GUIDE.md)：四種輸入法、省略聲調、Shift、Caps Lock、符號表、倉頡提前選字與候選窗比例；Windows 為主、macOS 補充
- [Windows 安裝與使用指南](WINDOWS_INSTALL.md)：安裝精靈、啟用、選字、新版設定與解除安裝
- [Linux 安裝與使用指南](LINUX_INSTALL.md)：Ubuntu 24.04 的套件安裝、Fcitx 5 設定、注音選字與實拍圖
- [Linux `./configure` 編譯安裝與使用指南](LINUX_CONFIGURE_INSTALL.md)：Ubuntu 24.04 的原始碼安裝、啟用、試打與移除
- [iOS 安裝與使用指南](IOS_INSTALL.md)：App Store 安裝、加入鍵盤、日常操作與實體鍵盤編輯器
- [Android 安裝與使用指南](ANDROID_INSTALL.md)：Google Play 正式版安裝、啟用鍵盤、觸控與實體鍵盤操作
- [BUILDING.md](BUILDING.md)：各平台建置、測試、安裝與打包
- [五平台心經長文 functional test](tests/HEART_SUTRA_FUNCTIONAL.md)：關閉關聯詞庫後逐字輸入，核對全文及每字候選順位
- [Linux／FreeBSD Guanyinma 接合](docs/GUANYINMA_LINUX_ADAPTER.md)：現行核心、桌面偏好、詞庫管理與分層驗證
- [Windows TSF README](Source/Loaders/Windows-TSF/README.md)：Windows frontend
  的實作、部署及驗證細節
- [Android IME README](Source/Loaders/Android-IME/README.md)：Android 鍵盤配置、
  建置與啟用方式
- [iOS Keyboard README](Source/Loaders/iOS-Keyboard/README.md)：iOS extension 架構、
  建置方式與平台限制
- [CHANGELOG.md](CHANGELOG.md)：版本更新內容
- [App Store / Google Play 素材](StoreAssets/README.md)：商店圖片、來源截圖、內文與發布管道
- [Installer README](Installer/README.md)：macOS 安裝包、簽署及 notarization
- [LICENSING.md](LICENSING.md)：Yahoo BSD、原創 frontend／AI 資料 MIT 與第三方授權範圍
- [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)：第三方素材與授權

## 詞庫與限制

**本專案可授權的 AI 文章與資料庫原創內容採 MIT 授權。**
`DataSource/AISyntheticArticles/` 的 AI 文章，以及
`DataSource/AISyntheticBigram/` 的 AI 合成語料與本專案原創的衍生資料庫內容、
bigram 資料、計數及權重，包括匯出檔及併入資料庫的相應部分，
在專案權利人有權授權的範圍內允許使用、重製、修改、散布、商用、模型訓練與評測，
須保留適用的 MIT 著作權與授權聲明；第三方資料維持各自授權。範圍詳見
[AI 資料聲明](LICENSES/AI-DATA-NOTICE.txt)。

公開 repository 內含 McBopomofo 的字音與詞頻資料，以及 33 份以 MIT License
釋出的分類關聯詞詞庫。分類詞庫由自動化方式生成、推論與整理，沒有逐筆人工校正，
可能含有錯誤；不保證正確性或完整性，詳見
[`DataSource/chichi77Collection`](DataSource/chichi77Collection/README.md)。

六大平台均提供「好打注音」整句組字模式，
並可切回傳統逐字注音；已發布套件的功能仍以各版本安裝指南為準。目前原始碼共用預先產生的
1.5.3 模型，平台建置只驗證與複製，不各自重建。模型以 McBopomofo 的 MIT 授權資料為基礎，
Bigram 使用 2,300 篇合成文章建模，固定 131 篇文章驗證，並依專案流程整合詞條與讀音補充；
不使用 Yahoo 未釋出的中研院語料。來源及內容雜湊以[模型 manifest](DataSource/AISyntheticBigram/smart-mandarin-model-manifest.json)為準。
合成資料不代表完整的臺灣繁中語料分布，也不保證各種文章都能免選字。

<a id="english"></a>

## License

This is a mixed-license repository. Original Android, iOS, and Windows TSF
frontend material is Copyright (c) 2026 Chui-Ping Cheng and distributed under
the [MIT License](LICENSES/MIT.txt). The original Yahoo! KeyKey source and
modifications derived from it remain under the BSD 3-Clause License in
[LICENSE.txt](LICENSE.txt).
See [LICENSING.md](LICENSING.md) for the scope map and
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) for third-party material.
