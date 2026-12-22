# 程式與 SDD 索引

查找正式程式對應的主要規格，依[程式與 SDD 索引規範](../standards/sdd/source-index.md)維護。

計算 SHA-256：在 repo 根目錄執行 `shasum -a 256 <程式路徑>`。

| 程式檔案路徑 | SHA-256 | 主要 SDD 文件路徑 |
|---|---|---|
| [`src/bin/coverage-run.rs`](../src/bin/coverage-run.rs) | `a30027aba008daa0350fb28cf026158fc5257dcbf017ee32af9ba514e0992c57` | [specs/bin/coverage-run/spec.md](bin/coverage-run/spec.md) |
| [`src/bin/coverage-gate.rs`](../src/bin/coverage-gate.rs) | `99e9b5226aee02f65ce4a6e3acb4a3a7daffc5e62f8cfac1d9a9f5cc80326553` | [specs/bin/coverage-gate/spec.md](bin/coverage-gate/spec.md) |
| [`src/cli/mod.rs`](../src/cli/mod.rs) | `4def76d0a33dcc184dba78f955a8ca91a899499235642d05d519e7cec349c7d3` | [specs/cli/spec.md](cli/spec.md) |
| [`src/config/mod.rs`](../src/config/mod.rs) | `ab72f35e6996d4085c922ea60f74b00adeb11568048e59f0529eb9a2e8eb7353` | [specs/config/spec.md](config/spec.md) |
| [`src/lib.rs`](../src/lib.rs) | `bc0695152d9c1aa9c28ead276d933e88d77421c189f3b4c17f289ed38db458b8` | [specs/cli/spec.md](cli/spec.md) |
| [`src/main.rs`](../src/main.rs) | `a3bad942dad47c5c51db7dd0b7e45be86e0eb05ceda6033771522376655ed8dd` | [specs/cli/spec.md](cli/spec.md) |
| [`src/rclone/mod.rs`](../src/rclone/mod.rs) | `b6c79ab66f2bdd784b1b37a76cf57f1a2281d0f430f9c6037c171248c6f9a52b` | [specs/rclone/spec.md](rclone/spec.md) |
| [`src/runner/mod.rs`](../src/runner/mod.rs) | `f1b0ed9168853bbc78e043aab58f647fa760d3f9e2c7aba3a99cc1ba5547e8cf` | [specs/runner/spec.md](runner/spec.md) |
| [`src/tools/atomic_file.rs`](../src/tools/atomic_file.rs) | `4ced3590ec9ce7cfbf1c9cdcf63baaa90de6494a0df9b3542bb3ec3105a83db9` | [specs/tools/atomic_file/spec.md](tools/atomic_file/spec.md) |
| [`src/tools/file_lock.rs`](../src/tools/file_lock.rs) | `e0011f05026eb983170dcfecf245c21c59995d7b9aabebfefcd519371bd5cc2d` | [specs/tools/file_lock/spec.md](tools/file_lock/spec.md) |
| [`src/tools/mod.rs`](../src/tools/mod.rs) | `ba92260e0adf0f46702e59f0cfd884d8ca6cf39690027011184c1728353fcb0e` | [specs/tools/atomic_file/spec.md](tools/atomic_file/spec.md) |
