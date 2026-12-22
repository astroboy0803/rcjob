# cli 使用範例

## 使用原則

- `gdrive:` 為示意的 rclone 遠端名稱，須先以 `rclone config` 建立；`~/Documents/work` 等為示意目錄。
- 範例中的輸出為節錄，實際內容依 rclone 版本與檔案而定。

## 管理工作

### 新增三種方向的工作

說明：

把本機目錄加入工作清單並指定方向。

規格依據：

- `CLI-02`

前置條件：

- 本機目錄已存在。

操作方式：

```bash
rcjob add ~/Documents/work gdrive:Backup/work --oneway
rcjob add ~/Projects/notes gdrive:Shared/notes --twoway
rcjob add ~/Pictures gdrive:Pictures --copy -- --exclude ".DS_Store"
```

預期結果：

- 依序印出 `added work  oneway  ~/Documents/work -> gdrive:Backup/work` 等行；`oneway` 與 `twoway` 另有一行提示；結束碼 `0`。

### 自訂名稱與衝突處理

規格依據：

- `CLI-02`

前置條件：

- 同上。

操作方式：

```bash
rcjob add ~/Projects/notes onedrive:notes --twoway --name notes-onedrive --conflict newer
```

預期結果：

- 新增名為 `notes-onedrive` 的雙向工作；衝突時較新的一份保留原檔名，另一份改名為 `.conflictN`。

### 查看、移除與重建基準

規格依據：

- `CLI-03`、`CLI-04`、`CLI-05`

前置條件：

- 已有工作。

操作方式：

```bash
rcjob list
rcjob list --format json
rcjob reset notes
rcjob remove ~/Projects/notes
```

預期結果：

- `list` 印出 `#  NAME  MODE  LOCAL  REMOTE  STATE` 表格；`reset` 讓 `notes` 下次帶 `--resync`；`remove` 只修改設定，不動任何檔案。

## 同步

### 先試跑再同步

說明：

確認 rclone 會做哪些變更後再正式同步。

規格依據：

- `CLI-01`、[runner](../runner/spec.md) `RUN-06`

前置條件：

- 已安裝 rclone 並設定好遠端。

操作方式：

```bash
rcjob --dry-run
rcjob
```

預期結果：

- 第一個指令每個工作都帶 `--dry-run`，最後印出 `Done: ... (dry run)`；第二個實際同步，全部成功時結束碼 `0`。

### 只同步部分工作

規格依據：

- `CLI-01`

前置條件：

- 同上。

操作方式：

```bash
rcjob run notes 1 -v
```

預期結果：

- 依序同步 `notes` 與編號 1 的工作，rclone 帶 `-v`。

## 組合使用

### 在排程腳本中判斷結果

規格依據：

- `CLI-08`

前置條件：

- 已有工作。

操作方式：

```bash
rcjob
case $? in
  0) echo "all synced" ;;
  4) echo "another rcjob is still running" ;;
  *) echo "check the output above" ;;
esac
```

預期結果：

- 依結束碼區分成功、鎖衝突與其他失敗。
