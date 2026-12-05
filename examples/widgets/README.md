# 控件展厅

通过左侧分类导航查看控件，右侧只展示当前分类。顶部切换明暗主题；Tab/Shift+Tab 切换焦点，Escape 退出。页面业务状态在切换后保留，弹出层在离开分类时关闭。

```sh
cargo run -p widgets --locked
cargo run -p widgets --no-default-features --features cpu --locked -- cpu
```

默认构建 CPU/GPU 两种后端，省略运行参数使用 GPU。第二条命令仅构建 CPU 后端。窗口自动验收可追加 `--smoke-ms 1600`，中途切换主题并进入菜单与弹窗页打开确认框，结束后退出。

| 分类 | 演示内容 | 源码 |
| --- | --- | --- |
| 基础控件 | 按钮、复选框、单选、文本输入、滑块、步进器和进度 | [basic.rs](src/pages/basic.rs) |
| 表单与选择器 | 校验、日期、时间、颜色、可编辑表格、分页和文件选择模型 | [forms.rs](src/pages/forms.rs) |
| 树、表格与分栏 | 树与表格选择联动、排序请求、分栏和多行文本 | [data.rs](src/pages/data.rs) |
| 布局与控件联动 | 展开容器、选择器、页签、图片、Canvas 和虚拟列表 | [composition.rs](src/pages/composition.rs) |
| 搜索、拖动与加载 | 搜索多选、页签排序与关闭、树拖动与加载、虚拟表格 | [interactions.rs](src/pages/interactions.rs) |
| 菜单与弹窗 | 下拉选择、菜单、右键菜单、确认弹窗和数值提交 | [overlays.rs](src/pages/overlays.rs) |

`src/main.rs` 处理运行参数，`src/app.rs` 协调消息和窗口生命周期，`src/app/views.rs` 构建导航、主题入口和当前页面。`src/pages/` 按演示主题保存状态和视图；布局与控件联动页刻意展示同页共享状态，其他分类不读取这些状态。

所有演示数据均在本地生成，文件选择只展示请求，不读写磁盘。字体通过系统字体发现与回退加载，复制粘贴使用原生剪贴板。完整控件接口与边界见[使用指南](../../docs/guide.md#controls)。

无需窗口的回归测试覆盖分类布局、页面切换、公共动作映射及下拉菜单定位：

```sh
cargo test -p widgets --no-default-features --features cpu --locked
```
