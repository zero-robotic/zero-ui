# 富文本编辑基础实施方案

## 需求评估与边界

业务需求整体符合 ZUI 的声明式 View、持久交互状态和单向数据流。Markdown 解析、语法隐藏、源码映射和导入导出策略属于应用；core、布局器及渲染后端不识别编辑器或 Markdown。

需要修订的约束：

1. UTF-8 字节是存储与事务单位；样式端点校验字符边界，用户导航/删除校验扩展字素边界。选区端点保存 affinity。不能把字符、字素、整形 cluster 混为一谈。
2. 使用不可变文档快照、文档版本、编辑请求 ID 和明确的确认/替换协议。普通 View 重建和编辑确认保留历史、选区及预编辑；外部替换必须显式协调或取消组合输入。仅比较字符串或递增 revision 无法区分这些情形。
3. 应用可以持有 rope/AST 等任意模型；框架快照是交换格式，不是应用必须采用的存储结构。编辑请求包含替换/格式事务和位置映射；应用可以接受、拒绝或变换，并负责源码映射。
4. 复用已有 TextGeometry 与最终排版结果，不另写字符宽度命中算法。富文本通过 TextService 扩展方法接入；不支持的服务显式报错，不能静默退化为纯文本。
5. 编辑算法与具体控件外观分离。原 edit 模块保持纯逻辑 Unicode 算法；富文本会话置于独立 widgets 模块，通过 api 的富文本契约调用文字服务，不让纯逻辑模块反向依赖 TextInput。
6. 撤销单位由编辑类别与显式分组控制；粘贴、格式修改、IME 提交是独立单位，连续输入可合并；预算同时约束文本、样式与历史，不能无限复制快照。
7. P1 长文档要求真实段落级失效、可见布局及锚点验证，不能用整篇排版后裁剪代替。行内对象采用明确原子占位语义；剪贴板格式接口由服务边界提供。

## 当前验收状态

状态按证据区分；自动化通过不代表真实系统输入法通过。

| 需求 | 实现与证据 | 状态 |
| --- | --- | --- |
| UTF-8 富文本及全部指定样式 | `text/rich.rs` 校验；API、混合样式排版、字体合成像素测试 | 已验证 |
| 统一整形、换行、基线、回退、双向布局 | `zui-text` 保留最终 Parley 布局；geometry/shaping/rich 测试 | 已验证 |
| 统一几何与跨样式/行/段落选择导航 | 公共 TextGeometry、RichEditor；控件拖动、Shift、Unicode 和视觉导航测试 | 已自动化验证 |
| 事务、精确范围和位置映射 | `RichEdit` 顺序事务、失败原子性及应用重放测试 | 已验证 |
| 内容/样式/选区历史与分组 | rich_edit 的输入合并、格式、粘贴、撤销重做测试 | 已验证 |
| IME 预编辑、候选位置和确认兼容 | 事件注入覆盖重排、滚动、延迟确认；真实预编辑换行、滚动、提交及撤销已观察，候选窗口仍缺证据 | **未完成真实平台验收** |
| 独立编辑内核及应用模型 | RichEditor 不依赖 TextInput；独立 rich-editor 应用重放编辑并回写版本 | 已验证公共接口路径 |
| 显示/源码分离及修正接入点 | 示例 SourceEdge；公共 set_selection/delete_range/transact/navigate 可供自定义控件使用 | 已实现；示例仅演示 Markdown 子集 |
| 段落样式 | 对齐/行高/间距/首行及悬挂缩进、拆合与历史测试 | 已验证 |
| 剪贴板扩展 | MIME 协议、应用 codec、纯文本回退测试；示例注入 NativeClipboard | 原生粘贴、撤销及重做已复测 |
| 行内原子对象 | U+FFFC、尺寸/基线/命中/选区/删除与 CPU/GPU 图片测试 | 已验证 |
| 长文档 | 有界段落缓存、可见区域快照、局部失效、锚点及 10,001 段测试 | 已验证；快照扫描仍为线性 |
| 编辑状态通知 | EditorState 与控件 State 事件 | 已验证 |
| 分层与特性隔离 | `check-dependencies.py` 对 28 包通过；workspace all-targets 编译通过 | 已验证 |

完整目标仍未完成；剩余工作是原生候选窗口位置、实际窗口缩放期间的组合输入验收，以及针对这些结果的最终审查。

## 改造前架构与兼容策略

改造前，`zui-api::text` 已有 TextPosition/affinity、TextGeometry、InteractiveTextLayout；`zui-text` 保留同一 Parley layout 用于几何，并导出公共 GlyphRun。基础 TextStyle 仍只覆盖统一字体/字号/行高/对齐，混合样式由新增 SpanStyle/RichText 提供。

`zui-widgets::edit::TextBuffer` 已有字素/单词操作及有界纯文本历史；TextInput 内仍持有组合输入、视觉导航、滚动和回写逻辑。不能要求 Zero Note 复制这些私有实现。现有 `revision` 强制重置语义应保持兼容，新增富文本协议单独定义。

## 已落地的公共基础（持续实施，非完整验收）

- `zui-api::text::{RichText, SpanStyle, RichEdit, RichSelection, PositionMap}`：不可变快照校验、顺序非重叠样式区间、原子替换与完整样式覆盖。样式空隙继承基础样式。格式事务的位置映射为恒等映射。
- `TextService::layout_rich`：富文本能力为显式扩展；Parley 实现统一整形后导出字形颜色、背景和装饰线，并保留同一布局的几何。
- `zui_widgets::rich_edit::RichEditor`：公开编辑会话；`transact` 原子提交多操作，每步范围相对于上一步结果，返回顺序位置映射。`insert`、`paste`、`format`、`delete` 和 `undo/redo` 共用事务路径。
- `EditRequest` 包含 base_version/version、操作、位置映射、选区与结果快照。应用按请求顺序更新自己的模型，再 `acknowledge(version, snapshot)`；可以合并确认到较新请求，但不能把修改后的快照冒充确认。需要拒绝/变换编辑时，明确 `replace_external` 开始新会话。目前未实现跨外部替换保留历史的重基协议。
- 预编辑只改变 `display_document/display_selection`，不改变已提交文档与历史；确认旧请求不会清除较新本地内容或预编辑。`commit_preedit` 是单独撤销单位，失败保留预编辑。正常格式、导航及文档事务在组合期间返回 Composing，不会暗中中断输入法。
- 自定义控件可直接使用 `navigate`、`selection_at`、`set_selection`、`delete_range`、`transact` 修正显示位置或变换操作，无需访问 TextInput 私有实现。Markdown 源码映射仍由应用实现。
- 历史当前保留有界快照，待确认队列也受数量和负载上限约束；达到上限返回 BudgetExceeded 并保持原状态。布局缓存和可见区域处理见下文；有界快照历史不等于 rope 存储，超大文档应用仍可自管存储。

验证命令：`cargo test -p zui-api`、`cargo test -p zui-text --tests`、`cargo test -p zui-widgets --test rich_edit`。目前覆盖 UTF-8 校验、混合布局/交互、事务样式拆分、Unicode 删除、格式撤销/重做、输入合并、原子粘贴、组合期间延迟确认和容量错误。后续控件、P1 和双渲染器证据见下文；真实平台 IME 尚未完成。

### 富文本控件接入

`RichTextInputView` 已接入公共 RichEditor，普通输入框保留原行为。应用收到 `RichTextInputEvent::Edit` 后回写 `document` 和 `version`；只有切换文档或明确拒绝/替换时才改变 `session`。`State` 事件可同步工具栏的选区、当前样式、组合状态、版本与撤销能力；错误通过 `Rejected` 和控件的 `sync_error` 查询暴露。

控件提供拖动/Shift 选择、方向键/单词/行导航、Ctrl/Cmd+A/C/X/V/Z、粗体/斜体命令、滚动和预编辑。测量与最终 prepare 使用相同文字服务；绘制、命中、选区与候选位置查询同一份准备结果。候选区域固定在视口有效边界内，滚动使光标暂时离开视口也不会把 IME 目标变成空值。样式背景先绘制，选区再覆盖其上，最后绘制字形和装饰。

`cargo test -p zui-render-check --test rich_text_input --no-default-features --features cpu`：4 项通过，覆盖跨段落替换/撤销还原样式和选区，指针拖动/键盘扩选，预编辑期间确认/缩窄/滚动，以及 1×/2× CPU 文字和选区像素。上述是事件注入及离屏测试，不等于真实系统输入法验收。

GPU 验证：`cargo test -p zui-render-check --test rich_text_input rich_selection_and_glyphs_gpu -- --ignored` 在沙箱内因 Metal 无可用 adapter 失败；获准在沙箱外执行后 1 项通过。CPU/GPU 均重放同一公共布局生成的绘制命令，后续增加合成斜体与行内对象验证，见下文。

### 字体合成与扩展剪贴板

`GlyphRun::synthesis` 使用框架自有的倾斜系数和逻辑像素扩张量，不暴露 Parley/Glifo 类型。文字服务导出字体选择产生的 synthesis，CPU/GPU 通过同一 Vello 适配规则绘制。位图字形转换保留倾斜，彩色/位图字形不扩张字重；轮廓字形支持合成加粗。真实可变字体字重仍使用 normalized coords，不重复加粗。场景验证限制非有限/过大的合成参数，脏区域按变换后的轮廓范围计算。

验证：rich 排版测试含合成斜体；CPU 和 GPU synthesis 测试确认普通/倾斜/加粗三种像素结果均不同。GPU 测试在有 Metal 权限的环境执行，2 项通过。已有位图字体、文字与局部重绘回归通过，局部重绘场景新增斜体/加粗变化。

`Clipboard::read_format/write_formats` 支持 MIME 数据交换，默认实现保留 UTF-8 纯文本。`RichClipboardCodec` 由应用实现格式优先级、导入和导出，`RichTextInputView::clipboard_codec` 接入 Ctrl/Cmd+C/X/V。复制总是附带纯文本备选，粘贴检查负载预算后作为一个撤销单元；剪切必须复制成功才删除。`rich_edit` 自定义格式测试验证样式导入、纯文本回退和一次粘贴撤销。桌面默认剪贴板适配仍只接受纯文本；需要原生 HTML/MIME 时应用注入支持这些格式的 Clipboard 服务，不宣称默认 OS 适配已经支持全部格式。

### 段落样式与排版复用

`RichText::with_paragraphs` 接受每个 LF 段落的 `ParagraphStyle`（含末尾空段）；支持对齐、行高、段前后间距、首行/悬挂缩进。`RichEdit::Paragraph` 修改选区涉及的整段并返回覆盖段落的变更范围；位置映射保持恒等。插入换行继承所在段落的样式，删除分隔符后保留前段样式；完整文档替换使用传入文档属性，保证撤销请求在应用重放后与会话快照相同。

Parley 按段落整形；全文结果统一平移字形、装饰、基线和几何，交互位置仍是全文 UTF-8 字节。CRLF 不暴露中间光标，末尾换行保留可编辑空段。`paragraph_cache_stats` 可检查实际整形/命中次数，缓存最多 128 段，同时约束源文本和字形负载；字体 epoch、样式、宽度或段落内容变化均影响缓存命中。清理系统字体热缓存同时释放段落缓存，调用方已经持有的布局仍有效。

验证：修改三段中的第二段，整形计数仅增加 1、缓存命中增加 2；段前间距同时平移绘制基线与光标；首行缩进、段落对齐、CRLF 导航、段落拆合/格式/撤销重放均有测试。`cargo test -p zui-text --tests` 17 项通过，`cargo test -p zui-widgets --test rich_edit` 8 项通过。

`layout_rich` 返回全文最终布局；长文档编辑使用下文的 RichViewport，仅布局可见区域。

### 原子行内图片

`InlineObject` 包含 UTF-8 字节位置、共享 ImageResource、逻辑尺寸和距顶部的基线。`RichText::with_objects` 要求位置递增、唯一且指向独立的 U+FFFC 字素，校验尺寸和基线；U+FFFC 占三字节，前后是唯一可编辑边界。未关联对象的 U+FFFC 仍作为普通文字处理。图片资源共享所有权，编辑预算计入对象元数据，图像像素预算由图像/绘制服务管理。

文字实现以同字节长度的零宽占位参与整形，再使用 Parley 的 in-flow box 提供尺寸与基线；导出 PositionedObject，图片和字形一起进入 CPU/GPU 公共绘制命令。几何对对象内部点击返回最近视觉边界，保留相邻对象/换行处的 affinity，选区包含对象矩形；标准控件在选中图片上绘制边框。

替换、切片、复制、粘贴、删除和历史均携带对象元数据并更新字节位置。图片为单一字素，因此 Backspace/Delete 不会拆分；不接受把组合附加符连接到占位符而破坏其原子边界的快照，失败保持原状态。Markdown 图片语法与图片文件加载仍由应用负责。

验证：`zui-text --test rich` 5 项通过（含基线、左右命中、前后光标、选区、相邻图片及 RTL 图片）；`zui-widgets --test rich_edit` 9 项通过（含删除、撤销、插入后的偏移和片段复制）；富文本 CPU 集成 6 项通过，`inline_image_gpu -- --ignored` 在 Metal 环境通过；api/widgets 无默认特性检查通过。

### 可见段落布局与滚动锚点

`zui-widgets::rich_viewport::RichViewport` 通过公共 `TextService` 实现可复用的可见区域布局，已接入 `RichTextInput`。它保留段落高度索引，仅准备可见段落、预取邻段以及选区端点邻段；离屏段落的字形和几何释放，高度在首次测量前为估值。返回快照仅包含已准备段落，离屏位置的光标查询返回 `UnpreparedPosition`。全文 `layout_rich` 仍可供导出或短文本调用。

内容变化保留相同前后段的布局，宽度/字体变化使段落布局失效。重排以视口顶部的文本位置和行内偏移恢复滚动；前方编辑先映射文本锚点，再更新高度索引。CRLF 在局部排版中去除分隔回车，同时保留全文位置。滚动触发布局准备，候选区域与绘制继续引用同一结果。

`cargo test -p zui-render-check --test rich_viewport` 三项通过：10,001 段文档初次准备少于 12 段，局部插入只新增一次实际段落整形；宽度变化及视口前方插入后保留文本锚点；CRLF 可见布局与全文布局的行数、高度及光标一致。测试还暴露了事务段落属性映射的重复前缀扫描，现改为一次建立段落起点索引；同一测试组在本机 debug 模式由约 11 秒降至约 0.15 秒（非性能基准承诺）。源快照对比、切段和全局字素边界仍为线性工作，不声称每次编辑均为常数时间。

接入后富文本控件 CPU/事件测试 6 项通过；编辑内核 9 项通过。独立 Markdown 映射示例已完成；真实平台 IME 的分项结果见文末。

### 应用独立源码模型示例

`examples/rich-editor` 是独立 workspace 应用，使用标准 `RichTextInputView`，未复制 TextInput 内部逻辑。应用侧 `MarkdownModel` 保存源码、显示快照、版本及带 affinity 的 UTF-8 源码映射；逐条重放 `EditRequest.edits` 并与请求快照核对后正常确认，不通过修改 session 来回写。

运行 `cargo run -p rich-editor -- cpu` 或 `gpu`。编辑区支持富文本输入，下面展示应用生成的源码及选区位置。解析/序列化明确限定为非嵌套粗体、斜体和行内代码的示范，非 CommonMark 实现；不支持的组合属性仍保存在 rich snapshot，具体限制见示例 README。生产项目应使用自身 AST 和保真序列化策略。

`cargo test -p rich-editor` 三项通过，覆盖隐藏标记两侧映射、UTF-8 非法位置、事务重放及过期请求拒绝、组合期间确认、撤销重做、跨段落粘贴与格式修改。首次 CPU 原生运行发现通用字体名 monospace 无法解析，已在应用层解析平台已安装的代码字体后再构造快照。裸可执行文件最初无法通过 CUA 定位；临时 app 包装后已取得原生绘制截图，详见下文。真实 IME 的分项结果见文末。

### 工作区与原生窗口检查

`cargo check --workspace --all-targets` 通过。新示例已在 `tools/check-dependencies.py` 中声明应用层允许依赖，并加入 CPU/GPU 特性隔离检查；`python3 tools/check-dependencies.py` 对 28 个包通过。

将示例包装为临时 macOS app 后，CUA 能取得窗口截图：普通、粗体、斜体、行内代码及源码面板均可见。实际粘贴检查暴露示例默认使用 UnavailableClipboard，现已启用 zui-app clipboard 特性并注入 NativeClipboard；修改后三项示例测试通过。当前原生工具输入尚未获得可靠的中文预编辑/候选窗口证据，剪贴板修正后的原生复测结果见下文，不能将窗口截图或单元测试视为真实 IME 验收。

### 最新回归结果

可见区域集成后再次验证：`cargo test -p zui-render-check --test rich_text_input -- --ignored` 三项 Metal GPU 测试通过；富文本 CPU/交互六项、可见区域三项、原有 TextInput 二十三项通过（其 GPU 项未在该命令中运行）。`cargo test -p zui-api -p zui-text -p zui-widgets --lib --tests` 全部通过。上述命令只证明其覆盖的自动化行为，真实系统 IME 按文末记录分项验收。


### 原生剪贴板复测与输入源限制

CUA 已在原生窗口通过按键插入 `ni`，版本递增且源码同步；随后粘贴“原生粘贴验证”，撤销后恢复原文本，重做后该中文文本重新出现，版本达到 7。由截图确认本次实际经过 NativeClipboard 和原生快捷键链路。

用户已授权临时切换中文输入源并在结束后恢复。系统键盘设置确认存在 ABC、简体拼音及另一输入法。两次 Ctrl+Space 尝试未出现可观察的输入源选择器，后续 `n`、`i` 仍按普通字母提交；SystemUIServer/ControlCenter 的读取超时，因此不能确认切换发生，也不能确认当前选中输入源名称。未修改已安装输入法列表或键盘设置。真实预编辑、候选窗口、重排及滚动的组合验证仍缺少证据，需要可操作的系统输入源菜单或人工协助。

输入源进一步核对：系统快捷键面板显示“选择上一个输入法”为 Option+Space，“下一个输入法”为 Control+Option+Space，均启用。按实际 Option+Space 尝试后，`ni` 仍作为两次普通文本编辑提交（版本由 7 到 9，composing=false），未出现候选窗口；再次发送 Option+Space 返回尝试前的输入源，但工具未暴露选中项，不能声称已确认恢复。此时自动化瓶颈是系统输入源切换/观测，需人工将示例切到简体拼音再继续验证。未更改任何快捷键配置。


### 2026-12-02 真实中文组合输入续验

本轮未切换输入源；当前系统已能产生中文 IME 预编辑。原生按键输入后，状态显示 composing=true，版本及应用保存的源码保持不变，预编辑带下划线。追加十个测试段落后向上滚动，编辑区确实回到文档开头，组合状态仍保持；继续输入会重新显示编辑位置。空格提交产生中文文本并仅增加一个文档版本，Cmd+Z 一次移除整次提交并恢复原位置。

旧运行实例曾出现长预编辑及提交内容在右侧裁剪的现象。确认当前构建并退出重启示例后，重新粘贴长中文段落可正常自动换行；连续真实拼音按键产生跨两行的下划线预编辑，composing=true 且版本保持 1、源码不包含预编辑。空格提交后版本为 2、composing=false，中文结果跨行显示；一次 Cmd+Z 后版本为 3、位置恢复 299，完整移除该次组合提交。未修改代码来掩盖旧实例现象，当前构建的复测结果才作为换行证据。

限制：应用窗口截图没有捕获系统候选窗口，因此候选窗口跟随位置仍未验收。拖动窗口边缘未观察到尺寸变化，不能声称实际缩放验收通过；已有宽度变化自动化测试与真实长预编辑换行是两项不同证据。输入源名称和先前原始输入源仍无法可靠读取，本轮未发送输入源切换快捷键，不宣称已确认恢复。当前尚未达到完整平台验收。


### 原生窗口缩放续验与候选窗口观测限制

通过原生窗口 zoom 操作及双击标题栏，截图尺寸在 1800×1364 与 3024×1778 之间实际变化。已有 `ni` 预编辑从放大窗口恢复原尺寸后仍显示下划线，版本 3 和 composing=true 保持。再次建立版本 4 的预编辑并放大窗口后，空格成功提交“你”，版本增加到 5、composing=false；恢复窗口后一次撤销恢复版本 6 对应的提交前内容。因此实际窗口尺寸变化期间的组合保持及后续提交路径已取得证据。

本示例编辑区仍保持约 240 逻辑像素宽度，窗口放大没有改变编辑区换行宽度；上述结果仅证明窗口 resize 不打断组合输入，不替代前述真实长预编辑换行及自动化宽度变化测试。窗口边缘拖动仍未成功改变宽度。

候选窗口检查：应用截图与 AX 树不包含系统候选列表；调用原生工具读取 `com.apple.inputmethod.SCIM` 返回 `noWindowsAvailable`。因此无法从当前工具得到候选窗口位置，不能标为通过，也没有证据判为产品失败。需要在系统桌面人工观察候选框与光标的相对位置，或提供包含候选窗口的屏幕截图。本轮没有切换输入源，窗口已恢复原尺寸。
