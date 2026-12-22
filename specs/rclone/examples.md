# rclone 使用範例

## 使用原則

- `/opt/homebrew/bin/rclone` 為示意路徑；正式程式由 cli 決定 rclone 位置。

## 執行一個工作

### 組參數、顯示並執行

說明：

依工作模式執行 rclone，並把實際指令顯示給使用者。

規格依據：

- `RCL-01`、`RCL-04`、`RCL-06`

前置條件：

- 已安裝 rclone，`job` 為已載入的工作。

操作方式：

```rust
use rcjob::rclone::{build_args, command_line, Flags, Rclone, SystemRclone};
let mut rclone = SystemRclone::new("/opt/homebrew/bin/rclone".into());
let args = build_args(&job, Flags { dry_run: true, verbose: false });
println!("$ {}", command_line(rclone.program(), &args));
let code = rclone.run(&args)?;
```

預期結果：

- 印出例如 `$ rclone sync '/Users/me/my docs' gdrive:Backup/docs --dry-run`；`code` 為 rclone 的結束碼。

### 檢查雙向同步的最低版本

規格依據：

- `RCL-03`、`RCL-05`

前置條件：

- 同上。

操作方式：

```rust
use rcjob::rclone::{parse_version, MIN_BISYNC};
let supported = parse_version(&rclone.version()?).map(|v| v >= MIN_BISYNC);
```

預期結果：

- rclone v1.76.1 得到 `Some(true)`；無法解析時為 `None`。
