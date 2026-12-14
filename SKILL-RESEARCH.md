# 本机 Skill 调研报告 —— 面向 Horizon SRP Rust 重写仓库的 README / 文档 / 表达改进

调研目标：查明本机实际安装的 skills，重点核实用户举例的 `academic-humanizer`，并筛出对本仓库（Rust-native Horizon SRP mod 重写；现有 `README.md`、30+ 个根目录 audit/closure md、`reference/` 与 `tools/`）有用的 skill，给出可落地的建议。

本报告只列出真实存在并已验证的 skill 路径；不存在的 skill 明确标注为“不存在”。

## 1. 已安装的 skill 目录（实测）

| 绝对路径 | 发现内容 | 说明 |
|---|---|---|
| `/Users/guish/.config/opencode/skills` | 89 个 skill 目录 | 最完整的一套；包含本报告涉及的全部 skill |
| `/Users/guish/.omp/agent/skills` | 77 个 skill 目录 | 子集（不含 `rust-*` 系列） |
| `/Users/guish/.cc-switch/skills` | 77 个 skill 目录 | 子集镜像 |
| `/Users/guish/.agents/skills` | 14 个 skill 目录 | cua / obsidian / defuddle / knap 等小子集 |
| `/Users/guish/Library/Application Support/xyz.chatboxapp.app/builtin-skills` | 9 个内置 skill | 含 `humanizer-zh`、`frontend-design` 等 |

以下常见位置经检查**不存在**：`~/.codex/skills`、`~/.omp/skills`、`~/.claude/skills`、`~/.config/claude/skills`、`~/.gemini/skills`、`~/.config/opencode/superpowers/skills`、`~/.local/share/opencode/skills`。

按文件名和 SKILL.md frontmatter 全盘搜索后确认：**名为 `academic-humanizer` 的 skill 在本机不存在**。最接近它的真实 skill 是 `awesome-ai-research-writing`（描述中明确包含 humanize，且带 `references/translation-and-humanize.md`）和 `humanizer-zh`。

## 2. 逐个 skill 详情

### 2.1 `awesome-ai-research-writing` —— 最接近“academic humanizer”的真实 skill

- **绝对路径（SKILL.md）**：`/Users/guish/.config/opencode/skills/awesome-ai-research-writing/SKILL.md`
- **相关参考文件（已验证）**：`/Users/guish/.config/opencode/skills/awesome-ai-research-writing/references/translation-and-humanize.md`（另有 `prompt-routing.md`、`prompt-index.md`、`upstream-skills.md` 等）
- **作用**：中英双语学术写作工具包；按任务路由做论文式写作、翻译、润色、缩写/扩写、去 AI 腔（humanize）、长英文句子解释、逻辑检查、评审式报告与证据型回答。核心规则包括：证据不足时弱化断言而非编造结果；默认直接产出成品而不是只给提示词模板；改写类输出优先给成品正文。
- **是否适用于本仓库**：**适用（部分，偏英语文案与表达）**。本仓库 README 和大量 audit 文档是英文技术写作，尤其需要“弱化无证据断言”“压缩长句”“去模板腔”的能力；但它面向学术场景，不应把 README 写成论文。
- **如何落地**：
  - 处理英文文案时先加载 `references/translation-and-humanize.md` 与 `prompt-routing.md`，再改写 `README.md` 的标题段与 `Notes` 段，以及 `BEHAVIOR-PARITY.md`、`COMPLETENESS-AUDIT.md`、`RUNTIME-GAPS.md` 等结论段。
  - 把“still partial / parity achieved”一类表述绑定到具体审计证据或具体文件，遵循其规则 6（证据不足则弱化），避免 `FINAL-CLOSURE.md` 式的绝对化措辞泄漏到 README。
  - 将冗长的英文长句拆成短句，保留技术术语；直接输出改后的正文，不附大段方法说明。

### 2.2 `humanizer-zh`

- **绝对路径（SKILL.md）**：`/Users/guish/.config/opencode/skills/humanizer-zh/SKILL.md`
- **副本（均已验证存在）**：`/Users/guish/.omp/agent/skills/humanizer-zh/SKILL.md`、`/Users/guish/.cc-switch/skills/humanizer-zh/SKILL.md`、`/Users/guish/Library/Application Support/xyz.chatboxapp.app/builtin-skills/humanizer-zh/SKILL.md`
- **相关参考文件（已验证）**：`/Users/guish/.config/opencode/skills/humanizer-zh/references/patterns.md`（另有 `examples.md`）
- **作用**：编辑、审阅、重写中文文本，识别聚簇出现的 AI 写作痕迹，同时严格保留原文事实、语义、立场、情态（可能/应当/未必）、因果方向、范围与先后关系。强调模式目录只是诊断工具，不是 AI 检测器。
- **是否适用于本仓库**：**适用，但仅限仓库中的中文内容**。实测含中文的文档为 `LANDED-SUMMARY.md`（约 405 个汉字）、`USER-RUN-DIAG.md`（约 39 个），另有 `PLAYABILITY.md`、`RECON.md`、`RUNTIME-GAPS.md`、`INGAME-CONTENT-AUDIT.md` 少量中文。英文 README 不属于它的目标。
- **如何落地**：
  - 对 `LANDED-SUMMARY.md` 与 `USER-RUN-DIAG.md` 的中文段落做全文审阅时，先读 `references/patterns.md`（完整模式、检测线索与例子都在其中）。
  - 改写时保留“可能 / 通常 / 应当 / 未必”等情态，不把局部判断扩成普遍结论、不把相关性写成因果；若自然度与原意冲突，先说明取舍并向用户确认。
  - 若要给这些中文段落配英文 README 摘要，只用其做语义保真检查，翻译与英文润色交给 `awesome-ai-research-writing`。

### 2.3 `doc-coauthoring`

- **绝对路径（SKILL.md）**：`/Users/guish/.config/opencode/skills/doc-coauthoring/SKILL.md`
- **作用**：结构化文档协作工作流，三阶段：上下文收集（问清文档类型、读者、期望影响、模板与约束）→ 逐节打磨与结构化 → Reader Testing（用一个没有上下文的新读者测试文档，发现盲区）。
- **是否适用于本仓库**：**高度适用**。仓库根目录平铺了 30+ 个 `.md`（`ASSET-CLOSURE.md`、`BEHAVIOR-PARITY.md`、`BUILD-STATUS.md`、`FINAL-GATES.md`、`VERIFY-DOCS.md` 等），而 `README.md` 只有 24 行，仅用 `*.md — build/parity/audit notes` 一笔带过，新读者很难判断该读什么。
- **如何落地**：
  - 用 Reader Testing 阶段让一个无上下文的读者仅凭 `README.md` 回答：这是什么、如何 `cargo check`、当前完成度在哪看、关键限制是什么；根据答不上来的点重写 README 的 `Layout` 与 `Notes`。
  - 在 README 里把散落的 audit md 按用途分组给出入口（构建状态 / 行为对等 / 资源 / 验证），并明确哪些是历史过程记录、哪些是权威结论。
  - 若用户要新建结构化文档，先走它的上下文收集阶段，不要直接堆文件；本调研本身不创建任何文档文件。

### 2.4 `writing-plans`

- **绝对路径（SKILL.md）**：`/Users/guish/.config/opencode/skills/writing-plans/SKILL.md`
- **作用**：为没见过代码库和规格的工程师写实现计划；要求明确文件、命名与签名、取自规格的值、每个任务对应的测试； bite-sized 任务、DRY、YAGNI、TDD、频繁提交；默认保存位置 `docs/superpowers/plans/YYYY-MM-DD-<feature-name>.md`。
- **是否适用于本仓库**：**部分适用**。仓库已有 `PARITY-PLAN.md`、`CUSTOM-MODEL-PLAN.md`、`REWRITE.md`、`RECON.md` 等计划/侦察类文档，可用它把它们从叙述式记录转成可执行任务清单。
- **如何落地**：
  - 针对尚未闭合的 parity/gap（参考 `RUNTIME-GAPS.md`、`reference/parity/gap_by_category.md`、`horizon-native-mods/srp_core/REWRITE-GAPS.md`），把计划改写成“改哪个文件 → 实现什么接口 → 用哪个命令/测试验证”的小任务。
  - 在文档里补齐当前缺失的“精确接口与精确测试”，而不只是描述目标；保留现有仓库的文档命名习惯，除非用户同意迁移到 `docs/superpowers/plans/`。

### 2.5 `ponytail`

- **绝对路径（SKILL.md）**：`/Users/guish/.config/opencode/skills/ponytail/SKILL.md`
- **作用**：懒人高级工程师模式——用能完整解决问题的最小改动，以及忙碌的人一眼能读完的回复；先确认改动必须触及的所有位置，优先复用仓库已有模式与依赖，结尾说明省略了什么与风险。
- **是否适用于本仓库**：**高度适用（作为表达与改动范围的约束）**。README 当前仅 24 行，本身很精简，改进时应保持这种密度，而不是膨胀成手册。
- **如何落地**：
  - 只补 README 真正缺的信息（构建命令已有；可补“当前状态/限制指向哪份权威文档”），不新增重复说明、不复制 audit 文档内容进 README。
  - 对每个建议的文档改动列出：必须触及的文件、可能破坏的读者预期、省略项与风险；回复保持一屏可读。

### 2.6 `rust-best-practices`

- **绝对路径（SKILL.md）**：`/Users/guish/.config/opencode/skills/rust-best-practices/SKILL.md`
- **作用**：写、审查、重构、调试或解释 Rust 时使用；目标是地道、健壮、可维护的 Rust（新 crate、模块、函数、结构体、trait、错误处理等）。
- **是否适用于本仓库**：**部分适用（技术准确性校验，而非文案风格）**。本仓库是 `horizon-native-mods/srp_core` 下的 Rust 重写 crate（`mod-srp-core`），README 里写到 `cargo check`、`src/lib.rs`、`src/srp_*.rs` 等具体事实。
- **如何落地**：
  - 改 README 前核对其中技术表述与真实代码一致：crate 名、模块结构、`cargo check` 所在目录、`srp_*` 文件职责；避免文档漂移。
  - 若 README 要说明如何构建/验证，先按该 skill 的规范确认命令与当前 `Cargo.toml`/工具链一致，再写进文档；不把“实验性/部分实现”的 crate 描述成生产可用。

### 2.7 `internal-comms`（已核实存在，但明确不适用）

- **绝对路径（SKILL.md）**：`/Users/guish/.config/opencode/skills/internal-comms/SKILL.md`
- **作用**：按本公司格式写内部沟通材料（状态汇报、领导更新、3P、公司通讯、事故报告、项目更新等）。
- **是否适用于本仓库**：**不适用**。这是面向公司内部读者的格式规范，与公开 GitHub 仓库 `huozemetou/horizon-srp-rust` 的 README/文档/表达改进无关。按用户提示排除，不为它编造落地方式。

## 3. 其他真实存在、仅作旁路的 skill（已验证路径，未深入阅读）

- `rust-code-review`：`/Users/guish/.config/opencode/skills/rust-code-review/SKILL.md` —— 若后续要审查实现代码而非文档，可用它。
- `output-skill`：`/Users/guish/.config/opencode/skills/output-skill/SKILL.md` —— 需要完整、不截断的长文档输出时参考。
- `recall`：`/Users/guish/.config/opencode/skills/recall/SKILL.md` —— 重建此前会话上下文时用，与本任务无关。

## 4. 推荐落地顺序

1. 用 `doc-coauthoring` 的 Reader Testing 重写 `README.md` 的 `Layout` / `Notes`，给 30+ 个 audit md 分组出入口。
2. 用 `awesome-ai-research-writing`（`references/translation-and-humanize.md`）压缩并去 AI 腔英文段落，按证据弱化断言。
3. 用 `humanizer-zh` 处理 `LANDED-SUMMARY.md`、`USER-RUN-DIAG.md` 的中文段落，保持语义与情态。
4. 用 `writing-plans` 把 `PARITY-PLAN.md` / `RUNTIME-GAPS.md` 类文档转成可执行小任务。
5. 全程用 `ponytail` 控制篇幅，用 `rust-best-practices` 校对 README 中的技术事实。

（说明：`academic-humanizer` 在本机不存在，本报告未为其编造路径；表中所有路径均已通过文件系统检查确认存在。）
