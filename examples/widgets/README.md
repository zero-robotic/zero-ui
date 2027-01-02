# 控件展厅

通过左侧分类导航查看控件，右侧只展示当前分类。顶部切换明暗主题；Tab/Shift+Tab 切换焦点，Escape 退出。页面业务状态在切换后保留，弹出层在离开分类时关闭。

```sh
cargo run -p widgets --locked
cargo run -p widgets --no-default-features --features cpu --locked -- cpu
cargo run -p widgets --no-default-features --features skia --locked -- skia
cargo run -p widgets --no-default-features --features skia-metal --locked
cargo run -p widgets --no-default-features --features skia-opengl --locked
```

默认构建 Vello CPU/GPU，省略运行参数使用 Vello GPU。其余命令依次选择 Vello CPU、Skia CPU、Skia Metal（仅 macOS）和 Skia OpenGL。同时编译多个后端时，可在启动时[选择引擎](../README.md#运行约定)。

窗口冒烟检查可在 `--` 后传入 `--smoke-ms 1600`，中途切换主题并进入菜单与弹窗页打开确认框，结束后退出。

| 分类 | 演示内容 | 源码 |
| --- | --- | --- |
| 信号与槽 | 文本输入、提交过滤、联动清空、动态计数 | [signals.rs](src/pages/signals.rs) |
| 状态与绑定 | 跨页预览、局部刷新、后台保存 | [bindings.rs](src/pages/bindings.rs) |
| 图表与监控 | 采样、暂停、指标卡与趋势图 | [dashboard.rs](src/pages/dashboard.rs) |
| 基础控件 | 按钮、复选框、单选、文本输入、滑块、步进器和进度 | [basic.rs](src/pages/basic.rs) |
| 表单与选择器 | 校验、日期、时间、颜色、可编辑表格、分页和文件选择模型 | [forms.rs](src/pages/forms.rs) |
| 树、表格与分栏 | 树与表格选择联动、排序请求、分栏和多行文本 | [data.rs](src/pages/data.rs) |
| 布局与控件联动 | 展开容器、选择器、页签、图片、Canvas 和虚拟列表 | [composition.rs](src/pages/composition.rs) |
| 搜索、拖动与加载 | 搜索多选、页签排序与关闭、树拖动与加载、虚拟表格 | [interactions.rs](src/pages/interactions.rs) |
| 菜单与弹窗 | 下拉选择、菜单、右键菜单、确认弹窗和数值提交 | [overlays.rs](src/pages/overlays.rs) |

`src/main.rs` 处理运行参数，`src/app.rs` 协调消息和窗口生命周期，`src/app/views.rs` 构建导航、主题入口和当前页面。`src/pages/` 按演示主题保存状态和视图；信号与槽、状态与绑定共用一个[响应式宿主](src/pages/reactive.rs)，通过同一份预览文字交换数据。

导航、主题切换和普通页面共用展厅的 `MessageRoutes`。基础控件页用 `ui.binding` 让滑块和步进器共享同一种更新消息。子页面定义各自的消息，展厅在组合页面时用 `ui.map` 接入。高级交互页用 `ui.route_actions` 分别处理同一页签控件的选择、关闭和排序请求。弹出层继续通过宿主读取触发控件的位置。

表单页的文件选择器用 `ActionRoutes::filter_map` 处理文件名变更，点击保存才产生文件保存请求。菜单弹窗页用两种载荷区分数值确认和拒绝。监控页的滑块、开关和暂停按钮直接发出类型化消息，定时采样仍由监控模型负责。

所有演示数据均在本地生成，文件选择只展示请求，不读写磁盘。字体通过系统字体发现与回退加载，复制粘贴使用原生剪贴板。完整控件接口与边界见[使用指南](../../docs/guide.md#controls)。

无需窗口的回归测试覆盖分类布局、页面切换、公共动作映射及下拉菜单定位：

```sh
cargo test -p widgets --no-default-features --features cpu --locked
```

## 信号与槽

```sh
cargo run -p widgets --locked -- cpu --page signals
```

1. 输入文字，观察字符数。点击“清空输入”时，按钮通过 `ui.connect` 直接清空输入框，字符数也会更新。
2. 输入文字并按 Enter。`map` 去掉首尾空白，`filter` 忽略空内容。一次有效提交会更新预览、清空输入并通知已挂载的计数器。
3. 取消勾选统计选项，计数器随子组件卸载并自动断开连接。再次勾选从零开始。
4. 进入“状态与绑定”页，调整刚才提交的文字的字号。两个页面通过属性共享内容，各自的控件无需访问另一页的实例。

## 状态与绑定

原 `settings` 示例已合并到此页：滑块与数值输入共享字号属性，预览自动跟随；输入草稿由控件管理，合法提交才更新属性。保存按钮由派生状态控制，后台任务只接收快照，结果回到 UI 线程后更新状态。保存仅发生在内存中，不修改系统配置。

页面通过 `ReactiveApplication` 和 `Region` 保留局部刷新，切换页面不会丢失属性。离开页面后已提交的保存任务仍可完成；宿主负责转发唤醒和连接生命周期。状态、绑定和事件只创建一次。

```sh
cargo run -p widgets --locked -- cpu --page bindings
cargo run -p widgets --no-default-features --features cpu --locked -- cpu --page bindings --smoke-ms 2000
```

直接以绑定页进入冒烟模式时，会修改字号并检查后台任务唤醒 UI；随后按展厅约定切换主题和弹窗并退出。

## 图表与监控

原 `dashboard` 示例已合并到此页，显示本地模拟数据，不连接外部服务。指标卡、进度和趋势每 250 ms 同步一次；暂停后仍可手动调整负载偏移。历史最多保留 120 个槽位，迟到采样显示缺测，不进行无限追赶。

采样开关和暂停按钮共用一个 `running` 字段，仪表盘通过 `ui.map` 将消息交给展厅。离开页面或窗口遮挡时停止采样，返回时按当前时间继续；用户手动暂停的状态会保留。采样与消息位于 `src/pages/dashboard.rs`，视图与回归测试位于同名子目录。

```sh
cargo run -p widgets --locked -- cpu --page dashboard
```

## 直接进入分类

`--page` 支持 `basic`、`signals`、`forms`、`data`、`composition`、`interactions`、`overlays`、`bindings`、`dashboard`。默认进入 `basic`。示例统一通过 `zui` 的 `dashboard` 功能启用图表和大屏组件。
