# rclone

## 基本資訊

| 項目 | 內容 |
|---|---|
| 類別 | 外部同步引擎（由使用者自行安裝的官方執行檔，rcjob 以子程序呼叫） |
| 精確版本與來源 | 查證時最新版 `rclone v1.76.1`（2026-12-09，`https://github.com/rclone/rclone/releases`）；本機實測版本：未查證（P3 安裝後補上） |
| 用途 | 執行 `sync`、`copy`、`bisync`、`mkdir` 與 `version`；負責所有檔案傳輸、比對與雲端授權 |
| 查證方式與日期 | `2026-12-22`；官方文件查證（bisync、sync、copy、全域結束碼、version、changelog）；尚未於本機實際執行 |

### 官方文件

- bisync：`https://rclone.org/bisync/`
- sync：`https://rclone.org/commands/rclone_sync/`
- copy：`https://rclone.org/commands/rclone_copy/`
- 全域結束碼：`https://rclone.org/docs/#exit-code`
- version：`https://rclone.org/commands/rclone_version/`
- changelog：`https://rclone.org/changelog/`

### 已核對契約與限制

- **sync**：「Destination is updated to match source, including deleting files if necessary」；過程中有任何錯誤時不刪除目的地檔案；支援 `-n, --dry-run`。官方文件未提及來源為空時的保護，rcjob 自行檢查。
- **copy**：「Doesn't delete files from the destination」；支援 `--dry-run`。
- **bisync 第一次執行**：第一次（同一組路徑）必須加 `--resync`，之後不加。`--resync` 等同 `--resync-mode path1`；`--resync-mode newer` 以修改時間較新的一份為準。兩邊的根目錄都必須存在，`--resync` 不會建立 Path2，因此 rcjob 在第一次非試跑時先執行 `rclone mkdir <遠端>`。
- **bisync 衝突**：`--conflict-resolve` 可用值 `none, path1, path2, newer, older, larger, smaller`（預設 `none`），resync 時不套用。`--conflict-loser` 可用值 `num, pathname, delete`（預設 `num`）；`--conflict-suffix` 預設 `conflict`。預設設定下 Path1 的 `file.txt` 改名為 `file.txt.conflict1`、Path2 的改名為 `file.txt.conflict2`，兩份都複製到另一邊；已存在時編號遞增。`--suffix-keep-extension` 會把後綴移到副檔名前（`file.conflict1.jpg`），rcjob 禁止使用者附加此旗標，以維持衝突檔偵測規則。
- **bisync 復原**：`--resilient` 讓較輕微的錯誤在下次重試而不需 `--resync`；`--recover` 嘗試在下次執行時自動從中斷復原（不保證）。
- **bisync 結束碼**：`7` 表示嚴重中止，需要 `--resync` 才能恢復；`1` 表示非嚴重失敗，重跑可能成功。
- **bisync 安全檢查**：刪除超過 `--max-delete`（預設 `50%`）時中止且不做任何變更；非 resync 執行時任一邊為空會失敗（「Empty current PathN listing. Cannot sync to an empty directory」）。
- **bisync 狀態位置**：macOS 為 `~/Library/Caches/rclone/bisync`（可用 `--workdir` 改變）；鎖檔 `PATH1..PATH2.lck` 也在此。程式崩潰或卡住時鎖檔會殘留並擋住同一組路徑的後續執行，需手動刪除，或使用 `--max-lock`（最小 `2m`，預設 `0` 永不過期）。rcjob 不預設 `--max-lock`。
- **全域結束碼**：`0` 成功、`1` 未分類錯誤、`2` 語法或用法錯誤、`3` 目錄不存在、`4` 檔案不存在、`5` 暫時性錯誤、`6` 較輕微錯誤、`7` 嚴重錯誤、`8` 超過 `--max-transfer`、`9` 成功但未傳輸（需 `--error-on-no-transfer`）、`10` 超過 `--max-duration`。
- **version**：第一行格式為 `rclone vX.Y.Z`，後續為 `- os/version: ...` 等資訊。
- **最低版本**：rcjob 要求 v1.66 以上才執行雙向工作。changelog 記載 v1.66 改用 snapshot 模型並以 `num` 為預設 conflict-loser；`--conflict-resolve`、`--conflict-loser`、`--conflict-suffix`、`--resync-mode`、`--resilient`、`--recover` 各自的引入版本：未查證，P3 以實機確認。bisync 於 v1.71.0 由 beta 轉為 stable（changelog 摘要，未逐字核對）。

### 適用 Patch

無

## 基本使用方式

```bash
rclone sync   "<本機目錄>" "<遠端>:<路徑>" --dry-run
rclone copy   "<本機目錄>" "<遠端>:<路徑>"
rclone mkdir  "<遠端>:<路徑>"
rclone bisync "<本機目錄>" "<遠端>:<路徑>" --resync --resync-mode newer   # 第一次
rclone bisync "<本機目錄>" "<遠端>:<路徑>" --conflict-resolve none --resilient --recover
```
