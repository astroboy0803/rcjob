# rcjob

以純 Rust 實作的 rclone 同步工作管理 CLI。把「哪些本機目錄、用什麼方向、同步到哪個遠端」記在設定檔裡，一個指令依各自方向全部同步一次。所有傳輸都由官方 [rclone](https://rclone.org) 執行檔完成；rcjob 不常駐、不排程，執行完就結束。

## 核心原則

- **只包裝、不取代 rclone**：rcjob 只維護工作清單、組出 rclone 參數並逐一執行；雲端授權（`rclone.conf`）與傳輸完全交給 rclone，rcjob 不讀寫任何憑證。
- **每個目錄各自的方向**：單向同步（`sync`）、單向複製（`copy`）、雙向同步（`bisync`）可混用。
- **先試跑**：`--dry-run` 是一級功能，每個 rclone 呼叫都會帶上。
- **防止誤刪**：本機目錄不存在（例如外接硬碟沒接上）或單向來源為空時不執行；雙向衝突永遠保留兩份。
- **看得到在做什麼**：每個工作執行前印出實際的 rclone 指令，可直接複製到 shell 重跑。

---

## 安裝

### 前置需求

- macOS（Apple Silicon）或 Linux。
- 官方 rclone；雙向同步需要 v1.66 以上：

  ```bash
  brew install rclone
  rclone config        # 建立遠端，例如名為 gdrive 的 Google Drive
  ```

### Homebrew（Apple Silicon macOS）

透過第三方 tap [astroboy0803/homebrew-tap](https://github.com/astroboy0803/homebrew-tap) 安裝預編譯執行檔，會一併安裝 rclone：

```bash
brew tap astroboy0803/tap
# 請先檢視 Formula/rcjob.rb，確認下載來源與 SHA-256
brew trust --formula astroboy0803/tap/rcjob
brew install astroboy0803/tap/rcjob
```

### 下載執行檔

從 [GitHub Releases](https://github.com/astroboy0803/rcjob/releases) 下載 `rcjob-darwin-arm64` 或 `rcjob-linux-arm64`，以同名的 `.sha256` 核對後放到 `PATH` 中：

```bash
shasum -a 256 -c rcjob-darwin-arm64.sha256
install -m 755 rcjob-darwin-arm64 ~/.local/bin/rcjob
```

### 從原始碼建置

```bash
git clone https://github.com/astroboy0803/rcjob.git rcjob
cd rcjob
cargo build --locked --release
install -m 755 target/release/rcjob ~/.local/bin/rcjob
```

---

## 快速開始

```bash
rcjob add ~/Documents/work gdrive:Backup/work --oneway
rcjob add ~/Projects/notes gdrive:Shared/notes --twoway
rcjob list
rcjob --dry-run      # 試跑：看看 rclone 會做什麼
rcjob                # 全部依方向同步一次
```

`rcjob list` 的輸出：

```text
#  NAME   MODE    LOCAL             REMOTE               STATE
1  work   oneway  ~/Documents/work  gdrive:Backup/work
2  notes  twoway  ~/Projects/notes  gdrive:Shared/notes  needs resync

config: ~/.config/rcjob/config.json
```

---

## 操作手冊

### 同步方向

| 旗標 | rclone 指令 | 行為 |
|---|---|---|
| `--oneway` | `rclone sync` | 遠端變成和本機一模一樣，**遠端多出來的檔案會被刪除** |
| `--copy` | `rclone copy` | 只新增與更新，不刪除任何檔案 |
| `--twoway` | `rclone bisync` | 兩邊的新增、修改、刪除互相同步 |

### 指令

| 指令 | 用途 |
|---|---|
| `rcjob add LOCAL REMOTE --oneway\|--copy\|--twoway [--name NAME] [--conflict MODE] [-- RCLONE_ARGS...]` | 新增工作；名稱預設取目錄名稱 |
| `rcjob list [--format text\|json]` | 列出工作（別名 `ls`） |
| `rcjob`、`rcjob run [JOB...]` | 同步全部工作；指定工作時須使用 `run` |
| `rcjob remove JOB` | 移除工作，不動任何檔案（別名 `rm`） |
| `rcjob reset JOB` | 讓雙向工作下次重新建立基準（`--resync`） |

`JOB` 可以是名稱、`list` 顯示的編號、本機路徑或遠端。

同步旗標：`-n`／`--dry-run` 試跑、`-v`／`--verbose` 讓 rclone 輸出詳細訊息、`--force` 允許單向同步空的來源目錄。旗標可直接接在 `rcjob` 後（`rcjob -n`），或寫在 `run` 之後（`rcjob run -n notes`）；不可寫在其他子命令前面。

全域旗標：`--config PATH` 指定設定檔、`--rclone PATH` 指定 rclone 執行檔。

### 附加 rclone 參數

`--` 之後的參數會存進工作，每次執行時附加在 rclone 指令後：

```bash
rcjob add ~/Pictures gdrive:Pictures --copy -- --exclude ".DS_Store" --bwlimit 4M
```

由 rcjob 管理的旗標（`--dry-run`、`--resync`、`--conflict-*` 等）不能附加。

### 雙向同步

- **第一次執行**：rcjob 先以 `rclone mkdir` 建立遠端目錄，再以 `bisync --resync --resync-mode newer` 建立基準；兩邊都有但內容不同的檔案，保留較新的一份。成功後 `list` 的狀態變成 `ready`，之後不再帶 `--resync`。試跑不會改變狀態。
- **衝突**：兩次同步之間兩邊都改了同一個檔案時，預設兩份都保留，分別改名為 `檔名.conflict1`（本機版）與 `檔名.conflict2`（遠端版）。rcjob 會在同步後列出這些檔案：保留要的那份並改回原名、刪除另一份，下次同步就會傳到另一邊。
- **自動挑選**：新增工作時用 `--conflict newer`（或 `older`、`larger`、`smaller`、`path1` 本機勝、`path2` 遠端勝），勝出的一份保留原名，另一份仍以 `.conflictN` 保留，不會被刪除。
- **需要重新建立基準**：rclone 回報嚴重錯誤（結束碼 7）時，rcjob 會提示：先確認兩邊內容，再執行 `rcjob reset <名稱>` 與 `rcjob run --dry-run <名稱>` 檢查後同步。
- **鎖檔殘留**：rclone 被強制結束時，可能在 `~/Library/Caches/rclone/bisync/` 留下 `.lck` 鎖檔，擋住同一組路徑的後續同步；依 rclone 訊息確認沒有其他同步在執行後刪除該檔案。

### 安全機制

- 本機目錄不存在時，該工作直接失敗，不呼叫 rclone。
- 單向同步（`--oneway`）的本機目錄是空的（`.DS_Store` 不算）時跳過，避免清空遠端；確定要這麼做時加 `--force`。
- 雙向同步另有 rclone 自己的保護：一次刪除超過 50% 的檔案時中止、任一邊為空時不同步。
- 同一份設定檔同時只能有一個 rcjob 在同步或修改設定，第二個會立即以結束碼 `4` 結束。
- 按 Ctrl-C 時讓目前的 rclone 正常收尾，剩下的工作不再執行。

---

## 結束碼

| 結束碼 | 意義 |
|:---:|---|
| `0` | 全部成功（含沒有工作、試跑成功） |
| `1` | 有工作失敗或被跳過，或其他執行期錯誤 |
| `2` | 命令列參數或輸入錯誤 |
| `3` | 找不到 rclone 或無法執行 |
| `4` | 另一個 rcjob 正在執行 |
| `5` | 設定檔無法讀取或內容不合法 |
| `130` | 同步過程被中斷 |

---

## 設定檔

預設位置為 `~/.config/rcjob/config.json`（有設定 `XDG_CONFIG_HOME` 時放在該目錄下），權限 `0600`。可用 `--config` 或 `RCJOB_CONFIG` 指定其他位置，`--rclone` 或 `RCJOB_RCLONE` 指定 rclone 執行檔。

```json
{
  "version": 1,
  "jobs": [
    { "name": "work", "local": "/Users/me/Documents/work", "remote": "gdrive:Backup/work", "mode": "oneway" },
    { "name": "notes", "local": "/Users/me/Projects/notes", "remote": "gdrive:Shared/notes", "mode": "twoway", "initialized": true }
  ]
}
```

欄位定義見 [config 規格](specs/config/spec.md#資料契約)。建議透過 `rcjob` 指令修改；手動編輯後若格式不合法，rcjob 會以結束碼 `5` 拒絕執行，不會自動修補。

---

## 開發

```bash
cargo test --locked                                  # 離線測試，以假的 rclone 執行
cargo clippy --locked --all-targets -- -D warnings
cargo run --locked --bin coverage-run                # 產生 coverage 報告（需相符版本的 LLVM 工具）
cargo run --locked --bin coverage-gate               # 逐檔 90% 門檻
```

發布新版：更新 `Cargo.toml` 的 `version` 並確認 CI 通過後，推送 `v<版本>` tag；`release.yml` 會建立 Release 並上傳執行檔與 `.sha256`。之後把 homebrew-tap 的 `Formula/rcjob.rb` 更新為新的下載網址、`version` 與 `rcjob-darwin-arm64.sha256` 的值。

## 專案文件入口

| 用途 | 路徑 |
|---|---|
| 總計畫與需求範圍 | [plans/rcjob/plan.md](plans/rcjob/plan.md) |
| 系統架構與安全邊界 | [plans/rcjob/architecture.md](plans/rcjob/architecture.md) |
| 未完成待辦 | [plans/rcjob/tasks.md](plans/rcjob/tasks.md) |
| 開發與 SDD 規範 | [standards/README.md](standards/README.md) |
| 程式與 SDD 索引 | [specs/index.md](specs/index.md) |
| 第三方依賴查證 | [dependencies/README.md](dependencies/README.md) |
| AI 協作指示 | [AGENTS.md](AGENTS.md) |

## 授權

MIT，見 [LICENSE](LICENSE)。rcjob 只呼叫 rclone 執行檔，不包含 rclone 程式碼。
