# 部署 NewPC 软件服务

[返回项目首页](../README.md)

客户端在编译时确定 HTTPS 服务根地址。服务器只监听回环地址，反向代理在对应域名和路径下提供 HTTPS。以下以 Debian、systemd 和 Node.js 20+ 为例。

## 构建和配置

在 Windows 仓库根目录配置 `client.local.json`，运行 `.\test.cmd` 和 `node deploy/package.mjs`。生成的 `NewPC-server.tar.gz` 包含 Windows 程序、服务端代码、后台页面、默认软件清单和模板。打包采用文件白名单，不包含本机配置、密码、令牌和运行数据。

复制 [site.example.json](site.example.json) 为 `site.local.json`，在部署机上保存。不要将生产配置提交到 Git。站点配置文件只允许以下字段。

| 字段 | 用途 |
| --- | --- |
| `site` | 必填的 HTTPS 站点域名，不带协议和路径 |
| `prefix` | 软件服务的路径前缀。与域名共同组成客户端的服务根地址 |
| `service` | systemd 服务名，不含 .service |
| `appDir` | 程序目录，位于 /opt 或 /srv 下 |
| `envFile` | 位于 /etc 下的环境文件，后缀 .env |
| `state` | systemd StateDirectory 名称，数据保存在 /var/lib 下对应子目录 |
| `port`、`bind` | 监听端口和回环地址。模板根据设置生成代理目标 |
| `adminUser` | 后台用户名，可用英文字母、数字、点、短横线和下划线 |

## 新装服务

已有站点配置或服务时，请直接阅读下方升级步骤。仅全新安装并且宿主机已有原生 Nginx 或 OpenResty 站点时，可以将生成的 `deploy.sh` 上传至服务器，以 root 执行 `bash deploy.sh site.local.json`。脚本要求精确匹配一个 server_name，遇到已占用的目录、端口或路由会停止。它会生成随机初始密码，写入受限的环境文件。只在可信终端读取该文件。

手动安装时在空目录解压部署包，执行以下命令。输出目录应当为空，模板文件不能直接安装。

```sh
node render.mjs /path/to/site.local.json rendered
```

1. 将服务程序放入配置的 `appDir`，保留 `NewPC.exe` 和 `server/` 的相对位置。用 root 安装渲染后的服务单元到 systemd 系统单元目录。
2. 在服务器的 `envFile` 路径创建仅 root 可读写的文件，权限设为 600。选择表中的一种后台认证方式。请勿在有日志记录的命令行中输入密码。
3. 将生成的 `location.conf` 合入对应 HTTPS 站点，或使用生成的 `Caddyfile`。保留转发目标的尾部斜杠，确保代理去掉路径前缀。使用容器代理时请单独核对回环地址的可达性。
4. 运行 `systemctl daemon-reload`，启用并启动配置的服务。验证代理配置后平滑重载。访问服务根地址，确认 `apps-v2.json` 返回清单、未登录访问 `admin` 返回 401、`NewPC.exe` 与待发布文件的 SHA256 一致。

## 服务环境

| 环境变量 | 用途 |
| --- | --- |
| `ADMIN_USER` | 登录用户名，默认值见 [defaults.json](../server/defaults.json) |
| `ADMIN_PASSWORD` | 通过受限环境文件提供至少 16 位的随机密码 |
| `ADMIN_SCRYPT` | 可替代明文密码，32 位十六进制盐值加冒号和 64 位十六进制摘要，设置后优先使用 |
| `NEWPC_BIND`、`PORT`、`DATA_DIR` | 监听地址、端口和清单数据目录。变更时须与代理和 systemd 权限匹配 |
| `NEWPC_RELEASE_FILE` | 本地已校验的正式版缓存，优先于在线查询 |
| `NEWPC_RELEASE_REPO` | GitHub 仓库，格式为 owner/repo。在线查询或定时同步时设置 |
| `NEWPC_RELEASE_TOKEN` | 可选，仅在线查询模式需要。使用限定目标仓库、只读 Contents 权限的令牌 |

首次搜索会通过 Python 3 从微软获取 WinGet 索引并写入数据目录。首次启动会将默认清单复制到数据目录。清单和文件下载可公开访问，禁止上传凭据、私有配置或无权分发的软件。

## 升级已有部署

先备份当前程序、服务单元、环境文件、代理配置及数据目录。保留现有用户名、凭据、目录、端口和站点路由。不要重跑首次部署脚本。按需在服务和定时任务中分别设置 `NEWPC_RELEASE_REPO`，再将已测试的服务代码从暂存目录更新到原位置。运行服务前确认新增的 `server/config.mjs` 和 `server/defaults.json` 随包存在。需要重载服务单元时再运行 `systemctl daemon-reload`。验证服务与下载文件，异常时切回备份并重新启动原服务。

## 自动同步 Release

- 在线模式使用 `NEWPC_RELEASE_REPO` 和 `NEWPC_RELEASE_TOKEN`。每次请求最多每 60 秒查询一次 GitHub。失败时保留已校验的缓存。
- 文件模式可通过独立定时任务执行 `python3 sync-release.py CACHE_FILE [SITE_DIRECTORY]`。运行账户须能使用 GitHub CLI 读取发布文件，任务环境单独设置 `NEWPC_RELEASE_REPO` 或 `GH_REPO`。缓存和站点目录只允许受信任的发布用户写入。服务用 `NEWPC_RELEASE_FILE` 读取同一缓存。可选的站点目录用于同步首页构建号、校验值和安装程序。
- 两种方式均检查正式版标签、文件大小、程序头和 SHA256。没有可用缓存时，下载路径提供随包程序，版本查询返回 503。发布客户端不会自动替换服务器代码。
