# 最小计数器

一个窗口、一段文字、一个按钮。完整应用代码位于 `src/main.rs`，没有剪贴板、定时任务或展厅功能依赖。

```sh
cargo run -p minimal --locked
cargo run -p minimal --no-default-features --features cpu --locked -- cpu
```

默认使用 GPU。点击“加一”更新计数；Tab 聚焦按钮，Space/Enter 激活，点击窗口关闭按钮退出。

1. `main` 选择后端，用 `Desktop::application` 设定初始计数并启动窗口。
2. `view` 根据计数构建标题和按钮。标题通过 `count.value()` 读取字段，按钮通过 `count.button("加一", ...)` 请求下一个计数。
3. `update` 更新普通 Rust 状态，宿主重新描述界面并刷新计数。

更多控件及共享状态的接入方式见 [应用状态与绑定](../../docs/guide.md#state)。

应用入口只依赖 `zui`。系统字体由 `zui/system-fonts` 可选能力提供；没有中文字体的系统需先安装中文字体。复制到独立项目时按[统一应用入口](../../docs/guide.md#entry)配置单个依赖。默认仅 GPU；CPU-only 构建省略运行参数也会选择 CPU。

无需窗口的回归测试：

```sh
cargo test -p minimal --no-default-features --features cpu --locked
```
