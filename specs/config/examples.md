# config 使用範例

## 使用原則

- `<config>` 為設定檔路徑、`/Users/me` 為示意 home；實際位置由 cli 決定。

## 讀寫工作清單

### 載入、加入並儲存

說明：

在既有清單加入一個雙向工作。

規格依據：

- `CFG-01`、`CFG-04`、`CFG-05`、`CFG-03`

前置條件：

- 呼叫端已取得設定檔鎖。

操作方式：

```rust
use rcjob::config::{Config, Conflict, Job, Mode};
let mut config = Config::load(Path::new("<config>"))?;
let local = PathBuf::from("/Users/me/Projects/notes");
let name = config.unique_name(&local);
config.add(Job {
    name,
    local,
    remote: "gdrive:Shared/notes".into(),
    mode: Mode::Twoway,
    conflict: Conflict::None,
    initialized: false,
    rclone_args: vec![],
})?;
config.save(Path::new("<config>"))?;
```

預期結果：

- 設定檔新增一個名為 `notes` 的工作（名稱已被使用時為 `notes-2`）。

### 依使用者輸入選取工作

規格依據：

- `CFG-06`

前置條件：

- 已載入設定。

操作方式：

```rust
let index = config.select("~/Projects/notes", &cwd, Some(Path::new("/Users/me")))?;
```

預期結果：

- 回傳該工作在 `config.jobs` 的索引；`"2"`、`"notes"`、`"gdrive:Shared/notes"` 也可選到同一個工作。
