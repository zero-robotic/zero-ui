# 内部机制与工程约束

[文档索引](README.md) · [应用指南](guide.md) · [路线图](roadmap.md)

面向框架维护者、自定义控件作者和平台适配者。应用接入不需要阅读全部内部机制；公共参数查 rustdoc，当前实现位置见模块表。

## 导航

- [分层与依赖](#architecture)
- [运行时与身份](#runtime)
- [事件、焦点与调度](#events)
- [布局与虚拟化](#layout)
- [文字、输入法与剪贴板](#text)
- [资源与绘制](#resources)
- [渲染缓存与性能](#rendering)
- [平台与可移植性](#platform)
- [检查入口](#validation)
- [工程约束](#工程约束)

<a id="architecture"></a>

## 分层与依赖

ZUI 采用声明式 View、保留式控件树、单向业务数据流、共享 Taffy 布局及 Vello CPU/GPU 渲染。下图表示运行流程，静态依赖以模块表为准。

```text
应用状态 → View → Tree 协调 → 布局/prepare → Scene → CPU/GPU → 窗口
    ↑                  ↓
    └── 业务动作 ← 输入、焦点与定时动作
```

上层只调用下层公开契约，下层不得导入或识别上层具体控件、业务消息、应用类型。回调契约由下层定义、上层注入；运行时回调方向不改变静态依赖方向。禁止通过类型标签、全局注册表、向下转换或 feature 绕过边界。

只有装配层选择布局、文字、剪贴板、平台及渲染实现；第三方类型留在对应适配器中。zui 统一入口只重导出和装配，底层不反向依赖它。以下是允许直接依赖的上限，并非每个模块都需要全部依赖；实际检查以 `tools/check-dependencies.py` 为准。嵌入式 Linux 后端是待实现方向，未列作现有 crate。

| 模块 | 单一职责 | 允许直接依赖的 ZUI 模块 |
| --- | --- | --- |
| `zui-state` | 单线程界面状态、作用域写入生命周期与读取依赖追踪 | 无；仅由上层应用装配使用 |
| `zui-types` | 几何、标识符、约束等少量基础值类型 | 无 |
| `zui-input` | 平台与 UI 共用的键盘、指针、触摸和输入法值类型 | types |
| `zui_widgets::edit` | 已提交文本、逻辑选择区、字素编辑与有限撤销历史 | 无 |
| `zui_widgets::virtualization` | 一维项目尺寸索引、可见范围、索引定位和滚动锚点 | 无 |
| `zui-paint` | 绘制描述、Painter/Renderer 契约及绘制资源标识 | types |
| `zui-image` | std 图片解码适配，返回公共图片资源 | types、paint |
| `zui-theme` | 语义化主题变量与通用样式值 | types |
| `zui-animation` | 时间推进、插值与动画状态计算 | types |
| `zui-api` | Widget、布局、测量、文字服务与事件等公共契约 | types、paint、theme、input |
| `zui-platform` | 输入、时间、唤醒和显示服务契约 | types、paint、input |
| `zui-layout` | Taffy 适配、布局算法与缓存 | types、api |
| `zui-text` | 文字服务实现、测量、排版与字体缓存 | types、api、paint |
| `zui_app::clipboard`（可选） | 桌面文本剪贴板服务实现与连接生命周期 | api |
| `zui-vello` | 渲染适配层内部共享的 Vello 命令转换与位图字形转换 | types、paint、image |
| `zui-render-cpu` | Vello CPU 适配及其资源管理 | types、paint、vello |
| `zui-render-gpu` | Vello GPU 适配及其资源管理 | types、paint、vello |
| `zui-opengl` | 可选桌面 OpenGL 控件、私有上下文/FBO 与图像回读适配 | types、api、paint（测试可使用 core、layout、text、render-cpu） |
| `zui-backend-winit` | 桌面平台服务实现 | types、paint、platform |
| `zui-core` | 节点生命周期、事件路由、焦点、失效与帧调度 | types、api、paint、platform、theme、animation |
| `zui-widgets` | 标准控件行为及其样式映射 | types、api、paint、theme、animation |
| `zui-extras` | 按 feature 启用的图表与大屏扩展，默认不启用任何组件 | types、api、paint、theme；dashboard 可依赖 widgets |
| `zui-extras::charts` | 数据映射、图表和仪表控件（内部模块） | types、api、paint、theme |
| `zui-extras::dashboard` | 大屏组合、面板及装饰控件 | types、api、paint、theme、widgets、charts |
| `zui-app` | 服务装配、启动、选择后端与配置 | api、core、state、types、paint、platform、backend-winit、render-cpu、render-gpu |
| `zui` | 面向应用的公开入口、重导出及默认桌面装配 | app、api、core、types、paint、platform、theme、widgets；layout、text、image、extras 按 feature 启用 |

`zui_widgets::edit`、`virtualization` 与 `zui_app::clipboard` 是内部模块职责，不需要重新拆成独立 crate。charts/dashboard 在 zui-extras 内按需启用。控件内部的公共外观层只解析视觉状态和绘制表面，不持有值、焦点或捕获。

业务持有持久数据与确认值，组件作用域持有共享界面状态，控件持有短期交互状态，core 持有节点、焦点和捕获，服务及后端持有其资源。平台只传递输入/唤醒，不解释业务任务结果；后台闭包不得直接访问 UI 状态。

<a id="runtime"></a>

## 运行时与身份

ViewSpec 创建/更新 Widget 并报告失效；Tree 负责生命周期和结构协调。Widget 通过公开的测量、prepare、输入和绘制契约工作，core 不注册标准控件类型。

| 变化 | 身份规则 |
| --- | --- |
| 同一父节点、同 Key、同控件类型 | 复用 NodeId 与局部状态，支持重排 |
| 无 Key | 仅同绝对位置且同类型时复用 |
| Key 或类型改变 | 替换对应子树 |
| 卸载后重新出现或声明式跨父移动 | 新实例；不恢复旧节点状态 |
| 同父重复 Key | 协调前拒绝，不修改原树 |

协调先验证节点/深度/叶节点/Key 和身份分配预算，再执行回调。卸载子先父后，挂载父先子后；无失败返回的用户回调不提供 panic 事务恢复。可能失败的解析应在生成 View 前完成。

无变化返回 None，配色返回 Paint，影响测量的内容/字体返回 Layout。结构和布局样式变化由核心提升失效；不能用一次 None 清除已有待处理工作。prepare 可因最终约束重新执行，paint 不承担业务副作用。

### 局部更新与托管子项

`ViewUpdate::Root` 保留默认整根更新；局部更新按目标节点缩小描述构造及协调范围。响应式 Region 在上层用通用标记定位节点，不向核心引入属性订阅。局部更新不是完全增量布局，也不改变 Key 规则。

`View::managed_children()` 将子项交给 `Widget::child_views`，不能同时声明静态子项或使用 Leaf。复用所有者时保留已生成子树；改变所有权、Key 或类型按对应规则重新协调。

布局及 prepare 成功后，`children_prepared` 报告直接子项的 NodeId、Key、LayoutTag 和父级局部几何；随后查询 child_views 并协调，必要时重新布局。最多 16 轮，失败保持布局失效，禁止发布不稳定 Scene。纯 Paint 也查询托管子项，但不重复报告未重算的布局。查询可能多次执行，不得消费一次性请求或执行 I/O。

### 宿主提交与失败

WidgetHost 将模型、Tree、布局和文字服务组合为 Application。重建请求合并到下一次绘制或控件输入前，依次协调、布局、prepare，再用已提交几何输入/绘制。隐藏或不可绘制时延迟工作并丢弃输入。

全部准备成功后才替换调用方 Scene；失败保留旧 Scene，但不保证所有控件私有缓存回滚。重试成功前不得继续命中或绘制未提交几何。窗口驱动保留错误来源，失败帧不呈现；当前 runner 返回错误并结束运行。

<a id="events"></a>

## 事件、焦点与调度

输入值由 zui-input 定义；zui-api 扩展控件事件、响应和服务契约。指针按逆绘制顺序命中，键盘/IME 路由到焦点节点。传播使用当前路径快照；`handled` 抑制默认行为，`stop_propagation` 停止后续接收者，两者独立。

`WidgetAction` 是不透明载荷，core 只添加真实来源 NodeId，Host 再映射应用消息。业务动作按顺序执行，不因刷新合并而丢失。直接焦点/捕获通知只采纳失效，避免递归转移。

默认 Tab/Shift+Tab 按树顺序导航；交互 Popup 通过 focus_scope 限制范围，背景快捷键和越界请求不能穿透。节点卸载、禁用或失焦按契约清理所有权。`FocusVisibleChanged` 表示键盘焦点提示，不改变焦点实际所有者。

`request_focus` 校验目标资格；`take_focus_request` 在成功布局后处理应用意图。容器可通过 focus_navigation/enter_focus 接管跨行导航，必须最终完成或取消意图，不能永久消费 Tab。未挂载节点不能直接聚焦。

### 坐标与显露

`ChildViewport` 的 translation 和 clip 只作用于后代，clip 在平移前应用。布局、绘制、命中、IME 和显露使用一致的逻辑坐标链；一次操作复用同一视口快照。逻辑到物理的 DPI 缩放只在呈现/平台边界应用一次。

`reveal_child` 从内向外显露目标区域，只改变偏移/绘制，不修改布局或拓扑。焦点改变可触发自动滚入；失败不回滚已改变的焦点。滚动裁剪不等于暂停控件的业务任务或动画。

### 按需调度

`Widget::animate(elapsed)` 接收宿主单调时间，返回失效和绝对未来期限。非未来期限报错；没有期限则撤销请求。静止时等待，不引入默认持续刷新。隐藏窗口暂停呈现；恢复时按实际经过时间推进，不能按 Wake 次数计时。

Host 统一通过 `animate_with_actions` 推进控件时钟、更新截止时间并派发定时动作。遇到待协调的 View 时，先提交新树，再推进控件时钟。窗口驱动使用 `Application::draw_frame`，接收准备帧期间产生的重绘、退出和业务唤醒请求。直接调用 `draw` 只生成场景，定时工作由 `animate_action` 或 `draw_frame` 推进。直接管理 Tree 的调用方须使用带动作的动画入口。普通光标闪烁在选区/组合输入期间暂停，不触发布局或反复更新 IME 区域。

`update_batch` 顺序处理同一尺寸/时间快照下的批内事件，合并刷新与最早期限；原生 Winit 驱动目前逐条传事件，不会自动批处理所有系统输入。

<a id="layout"></a>

## 布局与虚拟化

TaffyLayout 使用低层算法接口访问公共 LayoutTree，保留 ZUI NodeId，不建立第二套公开节点身份。布局使用逻辑 border-box；算法为 f32，公开几何转为 f64，不意味着获得 f64 计算精度。

计算前验证节点、样式及深度/轨道预算，计算后校验全部几何再写回。测量可重复执行，不得变更树结构；有限的负剩余内容空间在公共测量边界归零，非有限值仍报错。最终 prepare 使用最终内容尺寸，不能直接绘制最后一次试测排版。

`LayoutTree::cache_key` 显式启用跨帧缓存：None 保守重算，有效身份必须在测量输入不变时保持、内容或字体变化时更换。适配器缓存样式、Taffy 结果和子项顺序，变化向祖先传播，未变兄弟可复用；节点移除清理缓存，失败不提交本轮缓存。每次仍验证整棵可达树，不能宣称完全增量布局。

### 尺寸索引

ExtentIndex 只处理数值、范围和逻辑索引，不创建节点，也不认识业务 Key、焦点或行工厂。

| 模式 | 存储与操作 |
| --- | --- |
| fixed | 不分配逐项数组，单项定位 O(1) |
| variable | O(N) 稠密索引，查询与更新 O(log N) |
| estimated | 未测量区间隐式估值，更新按路径分配；查询与更新路径 O(log N)，扩容另计 |

尺寸须有限正数，gap 有限非负。window 返回半开索引范围及夹取偏移；首尾不额外加 gap，零视口为空。offset_for 支持四种对齐，anchor 只记录逻辑索引和项内偏移，数据变序须由上层重新映射业务 Key。

索引限制项目数、缓冲容量及总逻辑尺寸；巨大范围与最小项比例超过精度约束时拒绝，不能把索引范围直接交给低精度布局/渲染。VirtualList 使用可见片段局部原点并限制实际节点数。

稀疏压缩只删除恢复默认估值的路径，不淘汰有效测量。压缩临时预算不包括仍存活的旧缓冲；失败不替换旧索引。索引缓冲、UI 节点、原始数据、导航元数据、文本与渲染资源各有独立成本。

<a id="text"></a>

## 文字、输入法与剪贴板

TextService 输出框架自有布局和交互几何；Parley/Fontique 留在 zui-text。布局只调用测量契约，paint 接收已定位字形，CPU/GPU 不分别排版。

字体注册持有共享源数据及 face index，TTC 多面共享源；服务销毁不使已持有的布局/Scene 字体资源失效。system-fonts 是可选能力，ParleyText 的普通 Default/new 不因开启 feature 自动使用系统字体；Desktop 明确选择系统模式。Linux 系统字体需要 Fontconfig。

显式注册成功递增 font_epoch，失败不改变集合。替换文字服务应使用不同 epoch 或重建 Tree；只标记布局失效不足以清除控件内缓存。系统字体安装变化需重新创建服务和 Tree。按需加载系统字体不递增 epoch，弱索引及有界源缓存控制资源复用。

默认缺字策略保留原文并绘制字体字形 0；严格策略返回 MissingGlyph。缺字计数是字形数，不是字符数。默认策略不放宽格式、文本或字形预算；字体回退、彩色 Emoji 和各平台覆盖仍须专项验证。

### 最终布局与编辑几何

Text 控件保留最终排版和最近试测两个有界本地结果；颜色更新只需 Paint，内容/宽度/样式/字体 epoch 变化影响缓存。测量尺寸是 advance 与排版高度，不是墨迹边界；对齐后的字形可能超出 advance 宽度，裁剪由控件负责。

`TextPosition { byte_index, affinity }` 使用原始 UTF-8 偏移，软换行与双向边界不能丢失 affinity。cursor_at、caret、selection_rects 与 move_visual 使用同一布局；编辑与命中校验完整字素边界，不允许拆开组合字符。纯文本 TextBuffer 的逻辑导航不能代替视觉移动。

富文本 RichText/SpanStyle/RichEdit 契约、版本确认和撤销规则见[应用指南](guide.md#rich-text)。Parley 按段落缓存，RichViewport 只准备可见、预取及选区端点邻段；离屏位置查询可能返回 UnpreparedPosition。快照比较、切段和全局字素边界仍可能是线性工作，不能宣称每次编辑 O(1)。

### 输入法桥接

Widget 报告 text_input 的局部 cursor_area 和 generation；core 查询已聚焦、可用且几何有效的节点，换算并裁剪到窗口逻辑坐标；app 同步 ImeRequest，平台执行原生操作。首次先设置位置再启用，所有者/代次变化先停旧会话，相同请求不重复调用。

Host 派发 Preedit/Commit 前处理待更新描述，拒绝已失效的会话数据。失焦、隐藏、断开及更新/呈现失败均停用 IME；驱动独立维护窗口焦点，避免重绘误启用。原生事件本身没有框架会话 ID，因此不能保证隔离所有迟到事件。候选窗口和真实宽度重排的验收见路线图。

### 剪贴板服务

Clipboard 契约通过 EventServices 借用于单次事件，控件不保存引用，core 不解释内容；未注入时明确报 Unavailable。桌面 NativeClipboard 懒连接并保留实例，默认仅纯文本。系统读取字节限制不等于 OS 调用内部的分配上限，同步服务可能阻塞 UI。

异步适配若自行扩展，必须检查目标节点、编辑版本和选区有效性，不能把晚到内容写入新焦点。RichClipboardCodec 由应用决定格式优先级，复制仍应携带纯文本备选。

<a id="resources"></a>

## 资源与绘制

Painter/Scene 只描述公共图元、图片、字形和变换，不引用 Widget、Tree 或业务状态。第三方渲染类型只在适配层和 zui-vello 内部共享。Scene 命令不可变共享、写时复制，旧快照不被后续帧修改。

ImageResource 保存紧密、自上而下的预乘 RGBA8（sRGB 编码字节），长度为 width×height×4。from_rgba8 将直通 alpha 转预乘，透明像素 RGB 清零；from_premultiplied_rgba8 校验 RGB≤alpha。clone 保持 ImageId，重新创建相同像素产生新 ID。身份比较不扫描整张图。

单资源预算不包含输入字节、旧 Scene、解码临时量或 GPU 上传总量；不承诺所有分配均可恢复 OOM。默认 PNG 解码、字体位图适配与 OpenGL 回读最终都进入同一公共图片路径，不能混用上下行顺序或 alpha 约定。

字体绘制携带源、face index、字形、坐标和 synthesis。合成斜体/加粗由共享适配规则实现，真实可变字体字重不重复加粗；位图字形保留倾斜但不扩张字重。字形资源准备在帧级进行，局部绘制复用已准备资源；不得因某区域未绘制就跳过场景错误或预算校验。

<a id="rendering"></a>

## 渲染缓存与性能

当前使用 Vello CPU/GPU，具体包名及版本以 Cargo 配置为准。维护共享绘制语义与回归，不以选型替代硬件性能证据。CPU-only 不依赖 GPU 栈；升级第三方渲染库需固定版本、核对能力并重新执行相关像素与资源回归。

| 层次 | 复用内容 | 失效条件 |
| --- | --- | --- |
| Tree 子树绘制缓存 | 普通绘制命令 | 属性、几何、字体、裁剪、结构或控件报告失效 |
| CPU 保留渲染器 | PixelBuffer | 前后命令及帧参数变化产生损伤区域 |
| GPU 保留渲染器 | GPU 纹理 | 在临时区域重新绘制后复制回保留纹理，最后复制到新目标 |

损伤同时覆盖旧/新位置、删除、重排和裁剪变化。每个区域从背景重新合成全部相交内容，不能把半透明新图叠在旧像素上。比较实际命令，不以哈希相等代替正确性；无法确定边界、区域/面积/缓存预算超限时整帧回退。

scale、物理尺寸或背景变化触发整帧更新。CPU 系统呈现仍提交完整像素缓冲，GPU 不能假设交换链保留旧帧；不重新栅格化不等于没有呈现。失败使缓存键失效，下次有效调用重新绘制。

`Tree::set_paint_cache_budget` 限制描述缓存，0 禁用；DamageConfig 控制区域、比较描述和像素缓存预算。`paint_cache_stats/damage_stats` 是估算统计，不是进程 RSS，不含驱动和第三方工作缓冲。完整输出缓冲不能因缓存预算为零而省略。

Host 的 profiling 分别记录 View、协调、布局、输入、动画、Scene、Present 的 CPU 墙钟时间；GPU profiling 是默认关闭的单独时间戳能力，不支持则报错。端到端测试关闭插桩，核对图像/校验和，区分 CPU 准备、GPU 完成、显示传输和真实窗口 FPS。

<a id="platform"></a>

## 平台与可移植性

平台契约包含窗口事件、尺寸、时间、输入、唤醒和显示能力，不引用 Tree 或具体控件。EventWaker 只发 ExternalWake，任务结果由 UI 线程消费；业务定时、动画和外部结果不能互相覆盖。窗口未连接时允许队列等待，重连后唤醒处理。

### 桌面尺寸与窗口生命周期

布局/输入使用逻辑尺寸，surface 使用物理尺寸，缩放只应用一次。跨屏位置与 DPI 调整交给 winit，业务不重复 request_size 补偿。平台适配使用 surface 创建/销毁回调管理呈现资源，先释放呈现资源再释放窗口。

`ZUI_TRACE_WINDOW=1` 可记录物理/逻辑尺寸及 DPI。Windows 双屏验收应覆盖不同缩放比例，标题栏不同位置拖动、最大化后拖动还原和运行中改变缩放，检查尺寸不持续增长且命中/IME 位置正确。构建和离屏测试不能代替该验收。

通过 Git 接入的业务项目须更新自己的 rev 和 Cargo.lock；只更新本仓库锁文件不会更新消费者。不要让应用自行打窗口库补丁或建立重复 DPI 状态机。

### MCU 与无 GPU 设备

无 GPU 嵌入式 Linux 与 MCU 是不同路径。前者仍需显示/输入及实际设备装配；后者需受限布局、文字及绘制实现，通过公共契约注入。桌面软件渲染或 no_std 库编译不能证明固件可链接、启动或满足预算。

`tools/check-mcu.py` 对指定裸机目标执行 no-default-features 的库构建，集合与 features 以脚本为准。相关模块可能需要 alloc，固件须提供分配器；完整桌面 Taffy/Parley/Vello/窗口装配不在该检查集合。脚本不安装目标、不联网解析依赖、不回退宿主或跳过失败。

<a id="validation"></a>

## 检查入口

按修改范围运行专项测试，再执行所需工作区检查。以下为可重复入口，不是声称当前提交已执行的记录。

```sh
cargo fmt --all -- --check
python3 tools/check-dependencies.py
cargo test --workspace --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
# 可移植模块变更：先安装目标并准备离线依赖缓存。
python3 tools/check-mcu.py --target thumbv7em-none-eabihf
# 像素用例默认 CPU；需真实 GPU 的 ignored 用例另行执行并记录。
cargo test -p zui-render-check --test rich_text_input --no-default-features --features gpu -- --ignored
```

| 修改范围 | 首选回归位置 |
| --- | --- |
| 依赖与统一入口 | [依赖检查脚本](../tools/check-dependencies.py)、minimal 的 CPU-only / GPU-only 配置 |
| 状态、后台任务与宿主 | [zui-state](../crates/zui-state)、[zui-app](../crates/zui-app)、widgets 的绑定页 |
| 身份、焦点与托管子项 | [core 测试](../crates/zui-core/tests)、window-check/tests |
| 布局与虚拟化 | [布局实现](../crates/zui-layout)、render-check 的 virtual_list / stack / scroll 用例 |
| 文字和编辑 | [文字服务](../crates/zui-text)、[控件测试](../crates/zui-widgets/tests)、rich-editor |
| 图像、字形和区域重绘 | [离屏测试](../tools/render-check/tests) 中对应专项 |
| 原生窗口、输入法、DPI | [窗口检查](../tools/window-check)、目标平台人工验收 |

GPU 初始化失败不能当作通过；资源缺失须明确记录。原生限时退出只证明对应启动路径，不能证明鼠标/IME/跨屏交互。完整验收条件见[路线图](roadmap.md#criteria)。

## 工程约束

公共 API 使用框架自有类型，Taffy、Parley、Vello 和 winit 类型留在适配层。以下规则补充模块依赖表，适用于实现与评审。

### 状态与交互

- 业务值、选择、展开状态及最终提交由应用持有；控件只发操作意图，不能直接修改其他控件或绕过应用确认。
- 悬停、按压、编辑草稿等局部状态属于控件；焦点、捕获和节点生命周期由核心统一管理。
- 稳定 Key 表达业务身份，不用重排后的索引代替。删除、禁用、绑定变化及失焦应取消不再有效的交互和延迟请求。
- 绘制、命中、事件、焦点显露与 IME 候选区域使用一致的坐标与裁剪契约。
- 虚拟化回收节点不等于保存编辑会话；草稿恢复不等于焦点、捕获或 IME 预编辑保活。
- 时间由上层传入；无工作时等待，不引入默认持续帧循环。业务定时、控件期限和呈现重试不得相互消耗，错过期限不能无界补帧。

### 布局、绘制与错误处理

- 测量和托管子项描述查询必须可重复执行，不产生业务副作用；布局期间不能修改拓扑。
- 校验完整布局后再发布几何；准备或绘制失败不得呈现部分成功帧。不得承诺未实现的全树或控件私有缓存事务回滚。
- 绘制仅生成通用描述，渲染器不读取控件树、不识别控件类型；GPU 回读用于测试、截图或必要适配，不作为原生呈现默认路径。
- 缓存必须覆盖内容、布局、字体和资源变化等失效条件；旧 Scene 与资源快照保持有效，不以哈希相等替代正确性。
- 损伤更新需恢复旧区域，并处理裁剪、透明叠加、缩放与缓存预算；超限回退完整绘制，不能静默漏画。
- 统一控件外观优先复用公共绘制层；专用图元或 shader 需先有测量依据，不能将 CPU 提交变快解释为 GPU 执行变快。

### 资源与可移植性

- 输入、节点、文本、图片、历史、虚拟索引与缓存均需明确预算和超限行为，非法或非有限值不能静默吞掉。
- 单资源限制、缓存统计和空闲草稿预算不等于进程峰值内存或活动编辑总预算；共享快照、临时分配、驱动及第三方缓存另行计入。
- 后台任务使用有界队列与明确取消/过期结果策略，不直接访问 UI 状态；文件、网络与业务采样不进入解码、绘制或索引算法层。
- `no_std + alloc` 和裸机库编译成功不等于 MCU 可运行；仍需分配器、原子能力、字体、显示驱动及真实内存预算验证。
