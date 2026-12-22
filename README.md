# NewPC

在新 Windows 电脑上打开一个 EXE，同步常用软件清单，检测已安装的程序，再批量安装缺少的项目。

从仓库的 **Releases** 页面下载 Windows x64 版本。需要自行部署时，请阅读[部署指南](deploy/README.md)。

## 快速开始

1. 双击 `NewPC.exe` 进入「开发环境」。点击卡片下方的「安装」可单独安装一项。点击卡片主体可多选，也可用「全选未安装」勾选缺少的环境。
2. 要安装浏览器、编辑器等软件，请切换到「常用软件」。这里会同步发布者配置的软件清单，默认勾选后台推荐且未检测到的项目。手动勾选已安装的软件可重装。清单有变更时点击「同步清单」。
3. 核对底部已选项目，点击「一键安装」，确认来源和目标后开始。两个页面独立勾选，每次只安装当前页的选项。Windows 可能要求管理员权限。
4. 完成后自动复检。点击「详情」可复制诊断信息，失败且未检测到的项目可单独重试。新装开发环境后请重新打开终端。

## 安装和更新 NewPC

从 3.11.0 起，`NewPC.exe` 可以直接便携运行。要安装到本机，点击侧栏的「安装到本机」并确认，或运行 `NewPCSetup.exe` 打开安装确认窗口。两份文件内容相同。程序会复制到 `%LOCALAPPDATA%\Programs\NewPC`，为当前用户创建开始菜单快捷方式，并在 Windows「已安装的应用」中登记版本和卸载入口。卸载 NewPC 会保留已安装的开发环境、软件和个人设置。

左下角显示版本号，正式版还显示构建号。启动时会在后台检查更新，也可以点击「检查更新」。确认「更新并重启」后，程序会从官网下载新版，核对 SHA256 和 Windows x64 文件格式，再替换当前运行的副本。若无法启动新程序，会尝试还原旧文件。使用便携版时，请确保所在目录可写。

## 开发环境

打开「开发环境」后，卡片右上角显示安装状态，左下角显示本机版本。检测到版本管理器的默认设置时，优先显示该版本。否则显示本机检测到的最高版本。项目配置、虚拟环境和 PATH 可能影响终端实际使用的版本。

1. 点击卡片左下角的版本号或「选择版本」。小窗口可点击「版本管理」列，或选中一行后按 V 键。
2. 本机版本排在最前面。选中标有「可切换」的版本，点击「切换版本」并确认。切换后会立即复检管理器的默认设置。重新打开终端即可验证，项目级版本设置仍然有效。
3. 要安装其他版本，可从列表选择或输入完整版本号，点击「选为安装版本」。待安装版本显示在卡片中间，左下角保留本机版本。可为多个环境分别选择版本，最后点击「一键安装」核对版本和来源。
4. 清空搜索框，选中「默认安装方案」可取消版本指定。切换页面或重新检测会保留安装目标。关闭程序后待安装清单会清空，已确认的管理器切换会保留。

Node.js、Python 和 Rust 分别支持 [NVM for Windows](https://github.com/coreybutler/nvm-windows) 1.x 和 2.x、[pyenv-win](https://github.com/pyenv-win/pyenv-win) 和 [rustup](https://rustup.rs/)。这三种环境只有管理器目录内已安装的完整版本才可切换。未检测到管理器时，打开版本菜单可查看对应的安装指南。

Java 无需安装版本管理器。点击 Java 卡片左下角的版本号，选择已安装的 JDK 17 或 21 等版本，点击「切换版本」。确认目录和影响范围后，NewPC 会同步设置 `JAVA_HOME` 和 `Path`，并复检两者是否一致。重新打开终端或 IDE 后，用 `java --version` 和 `javac --version` 验证。

如果系统 `Path` 中已有 Java，切换会影响所有用户，可能需要管理员授权。此时仅支持位于 `Program Files` 下 Microsoft、Java、Eclipse Adoptium、Amazon Corretto、Zulu 或 BellSoft 目录中的完整 JDK。其他情况下只更新当前用户的环境变量。

未指定版本时使用下表的默认方案，跳过已经满足条件的环境。指定版本后，只有检测到该版本才会跳过。安装器可能替换当前版本或拒绝降级，NewPC 不会自动卸载旧版或改装其他版本。

| 环境 | 命令行名称 | 默认来源和组件 |
| --- | --- | --- |
| Go | `go` | [Go 官方](https://go.dev/dl/) Windows x64 稳定版 MSI，含 gofmt |
| Rust | `rust` | [rustup 官方](https://rust-lang.github.io/rustup/installation/other.html) x64 GNU 工具链，含 rustc、Cargo |
| Python | `python` | WinGet · Python 3.14 与 pip |
| Node.js | `node` | WinGet · Node.js LTS 与 npm。已有可检测的 Node.js 和 npm 时跳过，包括 NVM 管理的版本 |
| Java | `java` | 已有 JDK（含 17）时跳过。未安装时默认通过 WinGet 安装 Microsoft OpenJDK 21 |
| .NET | `dotnet` | WinGet · .NET SDK 10 |

Go 从官方清单选择 Windows x64 稳定版 MSI。Rust 列表读取官方近期发布记录。首次安装 Go 和 Rust 时会从官方站点下载安装包并校验 SHA256。检测到相应管理器时，指定的 Rust GNU 工具链、Node.js 和 Python 分别通过 rustup、NVM 和 pyenv-win 添加。安装后可在版本菜单中单独确认切换。

其余版本从 WinGet 查询，包括 Python 3.8 到 3.15、Node.js 偶数主版本 16 至 26、Microsoft OpenJDK 11、17、21、25 和 .NET SDK 6 至 11。具体版本以来源提供的列表为准。仅有嵌入式 Python 或 .NET 运行时时，仍可能缺少 pip 或 SDK。

Java 卡片优先显示 `JAVA_HOME` 指向的 JDK 版本。以 Microsoft OpenJDK 为例，Java 版本 `17.0.21.1` 和安装包版本 `17.0.21.103` 可以对应同一份 JDK。版本菜单会把两者放在同一行。只有 Java 运行时、没有 `javac` 时会提示「缺少 JDK」。

检测使用 Windows 卸载记录、常用安装目录、版本文件、程序资源和 PATH。扫描时不会运行发现的开发工具，结果留在本机。便携版和残留文件可能导致误判。安装后如显示「待复检」，请稍后点击「重新检测」。

## 统一安装位置

在「常用软件」顶部输入或浏览选择安装根目录，例如 `D:\Apps`。启动器按后台软件名称分目录，例如 `D:\Apps\Git` 和 `D:\Apps\Clash Verge Rev`。非法字符会替换为下划线，同名目录按清单顺序追加 ` (2)` 等编号。确认安装后会在本机记住根目录。「恢复默认」清空设置。已有软件不会自动迁移。

3.6 起支持上传 MSIX。Codex 桌面版使用 OpenAI.ChatGPT 条目和 OpenAI.Codex 包标识检测，独立于 Codex CLI。启动器从服务器下载并校验后通过 Add-AppxPackage 为当前用户安装。新版和后台读取 apps-v2.json，旧版清单隐藏 MSIX。

设置根目录后，MSIX、Chrome 和未识别到常用目录属性的 MSI 默认跳过。勾选「不支持指定目录时使用厂商默认目录」可允许本批次使用默认位置。根目录留空时全部沿用厂商默认位置。

启动器会向 Inno Setup、NSIS、7-Zip、可识别的 MSI 和 WinGet 传递目标路径。部分安装器可能忽略参数。安装返回成功但目标目录没有文件时会提示异常，不自动重试。已有文件的目录无法据此确认实际安装位置。

## 命令行

在启动器所在目录打开 PowerShell。先检查清单，确认后再安装。

`--dev` 只处理指定的开发环境，多个名称用英文逗号隔开。`--dev all` 表示全部六项。不能与 `--root` 或 `--allow-default` 合用。省略 `--dev` 时仍只处理后台软件清单。

用 `名称@完整版本号` 指定版本，每个环境一次只能选择一个版本，可以和未指定版本的环境混用。`--check` 只检查本机和安装计划，不联网核验指定版本是否可下载。`--silent` 对指定版本执行安装后会复查，未找到目标版本时返回 `1`。

```powershell
# 显示 NewPC 版本号
.\NewPC.exe --version | Out-String

# 切换至本机已安装的 JDK，也可用完整版本号。系统级切换可能弹出管理员授权。
Start-Process .\NewPC.exe -ArgumentList '--switch-java 17' -Wait

# 检查开发环境。确认后可将 --check 换成 --silent，直接安装缺失项
Start-Process .\NewPC.exe -ArgumentList '--check --dev go,rust' -Wait
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8

# 检查指定版本，不会执行安装
Start-Process .\NewPC.exe -ArgumentList '--check --dev go@1.26.3,rust@1.99.0,python@3.13.5' -Wait
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8

# 只检查，不安装
Start-Process .\NewPC.exe -ArgumentList '--check' -Wait
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8

# 预览各软件目录。改用 --silent 执行，去掉 --allow-default 可跳过已知无法指定目录的项目
Start-Process .\NewPC.exe -ArgumentList '--check --root "D:\My Apps" --allow-default' -Wait
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8

# 安装后台默认勾选的缺失项，启动器不再询问
$p = Start-Process .\NewPC.exe -ArgumentList '--silent' -Wait -PassThru
$p.ExitCode
Get-Content "$env:TEMP\NewPC-install.log" -Encoding UTF8
```

命令行不读取界面保存的目录，省略 `--root` 时使用厂商默认位置。每次运行覆盖上次日志。退出码 `0` 表示处理成功，包括跳过已安装项。`1` 表示处理失败或因不支持安装参数而跳过。`2` 表示参数错误。Windows 仍可能要求管理员授权。

## 维护软件清单

在可信设备上登录自己部署的管理后台，点击「搜索 WinGet ID」，输入名称、别名或 ID，例如 `CC Switch` 或 `vscode`。核对发布者和 ID 后点击「添加」，新行默认不勾选。已有行可点击 ID 旁的「查找」填入 ID。搜索结果也支持复制 ID。

仍可用右上角「添加软件」手动填写。设置默认选中状态，如需上传安装包请等待上传完成，再点击「发布清单」。客户端下次同步时生效。

| 安装来源 | 配置方式 |
| --- | --- |
| WinGet | 填写准确的包 ID，留空安装包。需要时自动补装 WinGet，安装时自动接受软件和源协议。 |
| MSI | 上传官方 MSI，启动器使用 `/qn /norestart`。 |
| EXE | 下载校验后识别 Inno Setup、NSIS。其他安装器仅支持下表中的专用参数，无法识别时跳过并记录原因。 |

### 静默安装规则

已上传的安装包不依赖 WinGet。新增 Inno Setup 或 NSIS 软件时，无需在启动器中注册 ID。识别依据是安装包前 8 MiB 的文件特征，实际是否完全静默取决于厂商实现。`--check` 不下载安装包，因此只报告计划，不验证 EXE 类型。

| 软件 | ID | 静默方式 |
| --- | --- | --- |
| Clash Verge Rev | `ClashVergeRev.ClashVergeRev` | `/S` |
| Google Chrome | `Google.Chrome` | `/silent /install` |
| Git | `Git.Git` | Inno Setup |
| Visual Studio Code | `Microsoft.VisualStudioCode` | Inno Setup |
| NVM for Windows | `AuthorSoftware.NVMWindows` | Inno Setup |
| Warp | `Warp.Warp` | Inno Setup |
| 7-Zip | `7zip.7zip` | `/S` |

### 新电脑缺少 WinGet

仅当待安装项依赖 WinGet 且本机缺少其执行别名时，启动器才会为当前用户尝试注册 App Installer。若仍不可用，将从[微软官方发布页](https://github.com/microsoft/winget-cli/releases/tag/v1.30.320)下载固定版本的 App Installer 和缺少的 x64 依赖，核对内置 SHA256 后调用 `Add-AppxPackage`。此流程不依赖 PowerShell Gallery。更新该版本时需同步检查 `launcher/src/winget.ps1` 的依赖清单及两个文件的哈希。

每批最多尝试一次，等待上限 10 分钟。网络、权限或系统策略可能阻止补装。失败时，相关项目显示错误，后续独立安装包照常处理。已有 WinGet 但软件源异常时不会自动重装。启动器不会更改执行策略或绕过 UAC。

单个安装包最大 2 GiB。运行前会核对 SHA256。清单和安装包默认可公开下载，请核实发布者签名及分发权限。不要上传账号凭据、订阅或私钥。

## 代码导航

| 目录 | 内容 |
| --- | --- |
| [launcher/](launcher/) | Rust 启动器。[界面](launcher/src/ui.rs)、[开发环境检测](launcher/src/dev.rs)、[版本选择](launcher/src/versions.rs)、[软件检测](launcher/src/detect.rs)、[清单解析](launcher/src/catalog.rs)、[下载校验](launcher/src/download.rs)、[静默安装](launcher/src/install.rs) |
| [server/](server/) | Node.js 服务。[HTTP 路由](server/server.mjs)、[后台认证](server/auth.mjs)、[清单与文件存储](server/storage.mjs) |
| [server/admin/](server/admin/) | 网页后台、表格编辑、上传进度 |
| [deploy/](deploy/) | Debian 部署指南、打包脚本、systemd 和反向代理配置 |
| [tests/](tests/) | 服务端接口测试和静默安装模拟测试 |
| [.github/workflows/](.github/workflows/) | Windows 构建、测试与自动发布 |

## 本地开发

开发环境图标来自 [Devicon v2.17.0](https://github.com/devicons/devicon/tree/v2.17.0)，按 [MIT 许可](launcher/assets/DEVICON-LICENSE.txt)使用。

Windows x64 需要 Rust stable、Node.js 18+ 和可用的 Rust 链接器。可使用 Rust 的 `stable-x86_64-pc-windows-gnu` 工具链，或与 CI 一致使用 MSVC 并安装 Visual Studio C++ 构建工具和 Windows SDK。安装后重新打开终端，让 PATH 生效。

运行 `check-env.cmd` 可检查 Node.js、Cargo、Python 和 tar，并在临时目录编译运行一个 Rust 小程序，验证链接器。Python 仅用于 WinGet 搜索，tar 用于部署打包。静默安装测试用 Rust 编译[模拟安装包](tests/fixture.rs)，记录调用参数并在临时目录验证目标路径。

要同步软件清单和更新，复制 [client.example.json](client.example.json) 为仓库根目录的 `client.local.json`，将 `NEWPC_SERVER` 改为你维护的 HTTPS 服务根地址，按需设置 `NEWPC_PUBLISHER`。同名环境变量优先。配置仅在编译时读取，服务地址与发布者会写入 EXE。不要在这些字段中存放密码、令牌或带签名的链接。未设置地址的本地构建仍能管理开发环境。

```powershell
# 在仓库根目录运行
.\check-env.cmd         # 检查本地开发环境
.\build.cmd             # 生成 NewPC.exe 和 NewPCSetup.exe
.\test.cmd              # 构建并运行全部测试
node deploy/package.mjs # 生成 Debian 部署包，需要 tar
```

本地启动后台时，先设置至少 16 位的环境变量 `ADMIN_PASSWORD`，然后运行 `node server/server.mjs`。用户名、端口和监听地址可通过 `ADMIN_USER`、`PORT`、`NEWPC_BIND` 设定，默认值见 [server/defaults.json](server/defaults.json)。首次启动将[默认清单](server/apps.json)复制到数据目录。WinGet 搜索需 Python 3.9+，Windows 使用 `python`，Linux 使用 `python3`。

## 自动发布

**发布前请核对仓库 About 中的 Website。** 官方工作流从 GitHub 事件中的仓库 Website 读取软件清单与更新的 HTTPS 根地址，使用仓库所有者作为发布者。该地址必须是自己控制的 NewPC 服务入口，末尾可带路径前缀。不要填写普通介绍页、外部站点或带凭据的网址。未配置时，正式构建会停止。修改 Website 只影响后续构建，已发布的程序仍使用编译时的地址。

推送到 `main` 时，只有启动器、Rust 依赖、工具链或构建脚本变更才触发 Windows 编译。也可在 Actions 中手动运行 [Windows 发布工作流](.github/workflows/release.yml)。管理页面、服务端和部署脚本改动单独运行 Linux 测试，不自动部署。

工作流从 [launcher/Cargo.toml](launcher/Cargo.toml) 读取版本号。首次发布或代码中的版本高于已发布的最高正式版时，直接使用代码版本。否则，每次触发发布的推送将最高正式版的补丁号加一。例如，代码仍为 `3.11.0` 时，接下来两次成功发布依次为 `3.11.1`、`3.11.2`。若将代码版本改成 `3.12.0`，下次就发布 `3.12.0`。草稿和预发布版不参与计算。

手动运行工作流或重跑已发布的构建不会额外增加补丁号。标签仍使用 `v3.11.1-build.17.1` 这样的格式，末尾两项为工作流运行编号和尝试次数。工作流只在临时构建目录里同步 `launcher/Cargo.toml` 和 `Cargo.lock` 的项目版本，不向分支回写提交。本地直接编译时使用代码中的版本。

测试通过后，工作流会将安装程序 `NewPCSetup.exe`、便携程序 `NewPC.exe`、含使用说明的 `NewPC.zip` 和校验清单 `SHA256SUMS.txt` 一起上传到 GitHub Release。清单包含三个下载文件的 SHA256。可用 `Get-FileHash .\NewPCSetup.exe -Algorithm SHA256` 核对安装程序。

## 配置与隐私

服务端部署文件、环境文件、个人凭据和实际数据目录应留在本机或服务器。仓库只提供示例配置。提交前运行 `git diff --cached` 检查待提交内容，勿将生产日志、备份和访问凭据加入仓库。
