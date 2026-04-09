# Joker

🤖 **现代化的终端AI助手** - 用Rust实现的Claude Code架构，功能强大、性能卓越。

![Rust](https://img.shields.io/badge/Rust-1.94+-orange.svg)
![License](https://img.shields.io/badge/License-MIT-blue.svg)
![Build](https://img.shields.io/badge/Build-Passing-green.svg)

---

## ✨ 功能特性

### 🚀 核心能力
- **智能对话** - 支持流式响应，自然的AI交互体验
- **工具执行** - 完整的API → 工具执行 → 结果反馈循环
- **代码理解** - 支持代码语法高亮（30+种语言）
- **文件操作** - 读取、写入、编辑文件内容
- **命令执行** - 安全执行bash/PowerShell命令

### 🛡️ 权限与安全
- **四种权限模式** - Default/AcceptEdits/Ask/Bypass
- **交互式批准** - TUI对话框实时确认敏感操作
- **规则过滤** - `always_allow`/`always_deny`/`always_ask`
- **超时处理** - 30秒倒计时自动拒绝
- **危险命令检测** - 自动识别并标记高风险操作

### 🤖 Agent系统
- **子Agent** - 独立部署的专用Agent
- **工作树隔离** - Git worktree实现环境隔离
- **自定义Agent** - TOML配置定义专业Agent
- **Agent协调** - 多Agent协作完成任务

### 🎨 用户界面
- **现代TUI** - 基于ratatui的终端界面
- **Agent状态面板** - 实时显示Agent状态和进度
- **工具执行面板** - 详细的工具执行结果
- **代码块渲染** - 美观的代码显示
- **进度跟踪** - 工具执行实时进度

### ♻️ 高级功能
- **API Key池** - 自动轮换多个API Key，无视5小时限额
- **成本追踪** - 实时统计API调用成本和token用量
- **命令历史** - 保存100条历史命令，支持搜索
- **会话持久化** - 自动保存对话，支持恢复
- **错误重试** - 智能错误处理和自动重试
- **优雅关闭** - 信号处理和自动清理

### 📊 可用工具（7个）
| 工具 | 功能 | 安全级别 |
|------|------|----------|
| `bash` | 执行shell命令 | 🔍 安全分析 |
| `file_read` | 读取文件内容 | ✅ 只读安全 |
| `file_write` | 写入文件内容 | ⚠️ 写操作 |
| `file_edit` | 基于diff的编辑 | ⚠️ 写操作 |
| `glob` | 文件模式匹配 | ✅ 只读安全 |
| `grep` | 文本搜索 | ✅ 只读安全 |
| `agent` | 启动子Agent | 🔧 需要权限 |

---

## 🚀 快速开始

### 安装

```bash
# 克隆项目
git clone <joker-repo-url>
cd joker

# 编译（需要Rust 1.94+）
cargo build --release

# 可执行文件位置
# Windows: target\release\joker.exe
# Linux/Mac: target/release/joker
```

### 初始化配置

创建配置文件：
```bash
# Windows
# 配置位置: F:\Rust\claude-rs\config.toml
# 或 %USERPROFILE%\.config\joker\config.toml

# Linux/Mac
# 配置位置: ~/.config/joker/config.toml
```

基础配置示例：
```toml
[api]
# API Key池 - 支持多个key自动轮换
api_keys = [
    "your-first-api-key",
    "your-second-api-key",
    "your-third-api-key"
]

# 也可以只用一个key
# api_key = "your-api-key-here"

base_url = "https://api.anthropic.com"
model = "claude-3-5-sonnet-20241022"
max_tokens = 8192
temperature = 0.0

[permissions]
mode = "default"  # default | accept-edits | ask | bypass
always_allow = ["file_read *", "glob *"]
always_deny = ["bash rm", "bash shutdown"]
always_ask = ["file_write *", "bash git push"]

[tools.bash]
timeout_seconds = 30
```

### 第一次运行

```bash
# 显示帮助
joker --help

# 交互模式
joker -ui

# 单次查询
joker --query "列出当前目录的Rust文件"
```

---

## 📖 如何使用

### 三种运行模式

#### 1. 现代TUI模式（推荐）`-ui`
```bash
joker -ui
```
- 现代化终端界面
- 实时状态显示
- 工具执行可视化
- 代码语法高亮

#### 2. 传统交互模式 `-i`
```bash
joker -i
```
- 简洁的命令行界面
- 适合日常使用
- 支持所有工具

#### 3. 单次查询模式 `--query`
```bash
joker --query "你的问题"
```
- 快速获取答案
- 无需进入交互环境
- 适合脚本集成

### 基本工作流程

1. **启动会话**
   ```bash
   joker -ui
   ```

2. **输入你的问题或任务**

3. **观察工具执行**
   - 查看工具执行面板
   - 监控进度状态
   - 确认权限请求

4. **获取结果**
   - 查看AI回复
   - 检查工具输出
   - 继续对话

5. **退出**
   - 按 `Ctrl+Q` 或 `Ctrl+C`

---

## 📚 命令详解

### CLI命令行参数

```bash
joker [OPTIONS]
```

| 参数 | 功能 | 示例 |
|------|------|------|
| `-ui, --ui` | 现代TUI模式 | `joker -ui` |
| `-i, --interactive` | 传统交互模式 | `joker -i` |
| `-q, --query <TEXT>` | 单次查询 | `joker -q "help me"` |
| `-w, --web-ui` | Web界面模式 | `joker -w` |
| `--port <PORT>` | Web端口 | `joker -w --port 8080` |
| `--cwd <PATH>` | 工作目录 | `joker -i --cwd /path/to/project` |
| `--retry` | 启用重试 | `joker -i --retry` |
| `--cleanup` | 自动清理 | `joker -i --cleanup` |
| `--load-agents` | 加载自定义Agent | `joker -i --load-agents` |
| `-h, --help` | 显示帮助 | `joker --help` |

### 交互模式命令

在交互模式中可使用以下命令：

#### 系统命令
```bash
quit / exit           # 退出程序
help                  # 显示帮助信息
clear                 # 清除对话历史
version               # 显示版本信息
```

#### Agent命令
```bash
agents                # 列出所有可用的Agent
create-agent <name>   # 创建新的自定义Agent
worktrees             # 列出Git工作树
```

#### 数据命令
```bash
tools                 # 列出所有可用工具
status                # 显示当前状态
retry-status          # 显示重试状态信息
```

### 工具使用说明

#### `bash` - 执行命令
```bash
# 让AI执行命令
"执行ls -la查看当前目录文件"
"运行cargo test测试代码"
```

#### `file_read` - 读取文件
```bash
"读取Cargo.toml的内容"
"读取src/main.rs的前50行"
```

#### `file_write` - 写入文件
```bash
"创建一个test.txt文件，内容是Hello World"
"把这段代码写入src/new_module.rs"
```

#### `file_edit` - 编辑文件
```bash
"在Cargo.toml中添加依赖tokio"
"修改main.rs的函数签名"
```

#### `glob` - 文件查找
```bash
"找出所有.rs文件"
"查找所有测试文件(*_test.rs)"
```

#### `grep` - 文本搜索
```bash
"搜索所有包含'async fn'的代码"
"查找错误处理相关代码"
```

#### `agent` - 子Agent
```bash
"用Agent来分析这个模块"
"让expert Agent重构这段代码"
```

---

## ⚙️ 高级配置

### API Key池（推荐）
用于多个key自动轮换，突破限额：

```toml
[api]
api_keys = [
    "sk-ant-key1-here",
    "sk-ant-key2-here",
    "sk-ant-key3-here"
]
```

工作原理：
1. 检测到额度错误（429/quota exceeded）
2. 自动切换到下一个key
3. 循环使用所有key

### 权限模式详解

#### `default` - 默认模式
- 读取操作自动批准
- 写入操作询问用户
- 危险命令拒绝

#### `accept-edits` - 编辑接受模式
- 文件编辑自动批准
- 其他操作询问用户
- 危险命令拒绝

#### `ask` - 询问模式
- 所有操作都需要确认
- 显示TUI权限对话框
- 30秒倒计时

#### `bypass` - 绕过模式（⚠️危险）
- 所有操作自动批准
- 无任何确认提示
- 建议仅在可信环境使用

### 自定义Agent

创建文件 `~/.config/joker/agents/code-reviewer.toml`:

```toml
name = "code-reviewer"
description = "代码审查专家"

prompt = """
你是一个代码审查专家。
审查代码时请关注：
- 潜在的bug和逻辑错误
- 安全漏洞
- 性能问题
- 代码风格和可读性
- 最佳实践遵循情况

请提供建设性的反馈和具体建议。
"""

tools = [
    "bash",
    "file_read",
    "grep",
    "glob"
]

# 可选配置
model = "claude-3-5-sonnet"
max_tokens = 4096
```

使用自定义Agent：
```bash
joker -i --load-agents
> 使用code-reviewer agent审查这段代码
```

### 错误重试配置

```toml
[tools.retry]
file_write.policy = "never"      # 写入操作不重试
file_edit.policy = "never"       # 编辑操作不重试
bash.policy = "default"          # bash命令默认重试策略
web_fetch.policy = "conditional" # 条件重试
web_fetch.condition = "transient" # 仅对临时错误重试
```

---

## 🎯 使用场景示例

### 场景1：代码分析
```bash
joker -ui
> 分析这个Rust项目的结构和主要功能
> 找出所有使用了async的函数
> 检查是否有未使用的依赖
```

### 场景2：代码重构
```bash
joker -ui
> 重构src/utils.rs提高性能
> 为新模块添加单元测试
> 更新Cargo.toml添加所需依赖
```

### 场景3：项目诊断
```bash
joker -ui
> 检查项目为什么编译失败
> 找出所有TODO和FIXME注释
> 分析代码复杂度
```

### 场景4：自动化任务
```bash
joker -ui
> 运行所有测试并修复失败
> 格式化所有代码
> 生成项目文档
```

---

## 📊 项目统计

| 阶段 | 文件数 | 代码行 | 功能 |
|------|--------|--------|------|
| Phase 1 | 15 | 2,240 | 核心引擎 |
| Phase 2 | 20 | 3,600 | 工具执行 |
| Phase 3 | 25 | 6,666 | 权限系统 |
| Phase 4 | 35 | 10,000+ | 完整TUI + 高级特性 |
| **当前** | **40+** | **12,000+** | **完整功能** |

---

## 🛠️ 架构概览

```
用户输入
  ↓
ModernUI (TUI界面)
  ├─ 消息显示
  ├─ 工具执行面板
  ├─ Agent状态面板
  └─ 实时进度
  ↓
Repl (对话引擎)
  ├─ 消息历史
  ├─ 工具循环
  └─ 结果处理
  ↓
AnthropicClient (API客户端)
  ├─ API Key池
  ├─ 自动重试
  └─ 错误处理
  ↓
ToolExecutor (工具执行器)
  ├─ 权限检查
  ├─ 工具注册
  └─ 结果转换
  ↓
ToolRegistry (工具注册表)
  ├─ bash, file_*, glob, grep
  ├─ agent (子Agent)
  └─ 自定义扩展
```

---

## 📖 更多文档

- [API Key池配置指南](API_KEY_POOL_GUIDE.md)
- [配置示例](config.example.toml)
- [项目结构](STRUCTURE.md)
- [项目总结](PROJECT_SUMMARY.md)

---

## 🤝 贡献

这是一个研究项目，基于对Claude Code的架构分析和重新实现。

当前状态：
- ✅ 完整工具执行循环
- ✅ 现代TUI界面
- ✅ 权限系统
- ✅ Agent系统
- ✅ API Key池
- ✅ 成本追踪
- ✅ 会话持久化
- ✅ 高级错误恢复

---

## 📄 许可证

MIT License - 基于对公开npm包的分析（研究目的）。

---

## 🙏 致谢

- 灵感来源于 Anthropic's Claude Code v2.1.88
- 使用技术栈：ratatui, tokio, reqwest, serde
- 重试设计参考 Netflix Hystrix 熔断器
- 工作树隔离基于原生 git worktrees
- UI设计参考 VS Code 扩展界面

---

**Joker v0.1.0** - 用Rust打造的智能终端AI助手

开始使用：`joker -ui` 🚀
