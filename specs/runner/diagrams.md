# runner 圖表

## 單一工作的處理流程

類型：流程圖

依據：

- `RUN-02`–`RUN-08`

本圖要回答的問題：

一個工作在什麼條件下會被跳過、失敗，或真正呼叫 rclone？

```mermaid
flowchart TD
    Start[開始一個工作] --> Exists{本機目錄存在}
    Exists -->|否| Fail1[失敗 不呼叫 rclone]
    Exists -->|是| Oneway{oneway 且來源為空 且未加 force}
    Oneway -->|是| Skip[跳過 不呼叫 rclone]
    Oneway -->|否| Twoway{twoway}
    Twoway -->|否| Run[顯示並執行 rclone]
    Twoway -->|是| Ver{rclone 版本 至少 1.66}
    Ver -->|否| Fail2[失敗 不呼叫 rclone]
    Ver -->|是| Init{尚未初始化 且非試跑}
    Init -->|否| Run
    Init -->|是| Mkdir[rclone mkdir 遠端]
    Mkdir -->|失敗| Fail3[失敗]
    Mkdir -->|成功| Run
    Run --> Code{結束碼為 0}
    Code -->|否| Fail4[失敗 結束碼 7 時提示 reset]
    Code -->|是| Post{twoway 且非試跑}
    Post -->|否| Ok[成功]
    Post -->|是| Save[寫回 initialized 並掃描衝突檔]
    Save --> Ok
```

## 雙向工作的初始化狀態

類型：狀態圖

依據：

- `RUN-05`、`RUN-06`、[cli](../cli/spec.md) `CLI-05`

本圖要回答的問題：

`initialized` 何時改變，以及哪些操作會帶 `--resync`？

```mermaid
stateDiagram-v2
    [*] --> NeedsResync: rcjob add --twoway
    NeedsResync --> NeedsResync: 試跑 或 bisync 失敗
    NeedsResync --> Ready: 非試跑 bisync resync 成功且已儲存
    Ready --> Ready: bisync 成功或失敗
    Ready --> NeedsResync: rcjob reset
```

`NeedsResync` 狀態的每次執行都帶 `--resync --resync-mode newer`；`Ready` 狀態不帶。
