# ZUI 文档

| 我想做什么 | 阅读入口 |
| --- | --- |
| 了解项目架构、定位模块 | [架构与模块说明](infra.md) |
| 开发应用、使用控件 | [应用开发指南](guide.md) |
| 实现控件、修改框架或适配平台 | [内部机制与工程约束](internals.md) |
| 判断未完成能力及验收范围 | [路线图与验收](roadmap.md) |

## 常用主题

- 应用：[依赖与启动](guide.md#entry) · [状态与后台任务](guide.md#state) · [宿主与窗口](guide.md#host)
- 绘制：[选择引擎](guide.md#renderers) · [内置后端](infra.md#内置后端) · [接入其他绘制库](infra.md#接入其他绘制库) · [嵌入 OpenGL 控件](guide.md#opengl)
- 界面：[布局滚动](guide.md#layout) · [虚拟列表](guide.md#virtual-list) · [控件](guide.md#controls) · [主题图标](guide.md#appearance)
- 内容：[纯文本与草稿](guide.md#text-input) · [富文本](guide.md#rich-text) · [图片与绘制](guide.md#graphics) · [图表大屏](guide.md#extras)
- 内部：[依赖约束](internals.md#architecture) · [节点身份](internals.md#runtime) · [事件与焦点](internals.md#events) · [渲染缓存](internals.md#rendering) · [平台](internals.md#platform)
- 验证：[示例](guide.md#examples) · [专项检查](internals.md#validation) · [待验收](roadmap.md#acceptance)

完整参数与错误类型查源码 rustdoc，可运行程序见 [examples](../examples/README.md)。文档维护遵循：模块职责写架构说明，用法写指南，契约写内部机制，待办写路线图；同一事实只维护一处，其余使用链接。能力与验证状态变化时同步更新对应入口。
