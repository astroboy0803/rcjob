# runner 使用範例

## 使用原則

- `<config>` 為設定檔路徑；呼叫端（cli）負責取得鎖、尋找 rclone 與解析 JOB。

## 依序執行工作

### 試跑全部工作

說明：

以試跑方式執行清單中的全部工作，並取得摘要。

規格依據：

- `RUN-01`、`RUN-06`、`RUN-10`

前置條件：

- 已取得設定檔鎖、載入設定，並建立 `Rclone` 實作。

操作方式：

```rust
use rcjob::runner::{run_jobs, Options, Session};
let selected: Vec<usize> = (0..config.jobs.len()).collect();
let mut session = Session {
    config: &mut config,
    config_path: Path::new("<config>"),
    home: Some(Path::new("/Users/me")),
    rclone: &mut rclone,
    version: rcjob::rclone::parse_version(&version_text),
    out: &mut std::io::stdout(),
    err: &mut std::io::stderr(),
};
let summary = run_jobs(&mut session, &selected, Options { dry_run: true, ..Options::default() });
```

預期結果：

- 每個工作印出標題與帶 `--dry-run` 的 rclone 指令，最後印出 `Done: ... (dry run)`；設定檔不變。
