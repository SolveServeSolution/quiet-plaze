# 公司服务器上的工作区

状态：已实现（2026-12-26），桌面端和服务器自己的网页。服务器本身见 [cloud-self-host.md](cloud-self-host.md)，用 Docker 部署见 [docs/selfhost/docker.md](../selfhost/docker.md)，这台电脑上的工作区见 [spaces.md](spaces.md)。

## 规则

- 两种人：**主人**（有服务器钥匙的，或 `OWNER_EMAIL` 用 Google 登录的）和**成员**（公司域名下的任何 Google 账号）。没有只读。
- 像 Outline 一样，一台服务器只有**一个工作区**（id 固定是 `w_company`）：服务器上所有文件夹都在里面，公司域名下的人一登录就都能看、能改。不能再建第二个，也没有「个人」；不想让同事看到的文件夹不要同步到这台服务器。唯一的例外是还没解密的端到端加密文件夹，只有主人看得到。
- 名字是 `WORKSPACE_NAME`；没设就用以前存下的名字，再没有就用公司域名。既没设名字也没开 Google 登录的服务器（只有钥匙）是一个人用的，没有工作区。
- 谁都能建文件夹，建好属于主人；最多 200 个。
- 只有主人能改名和删文件夹，能换钥匙、看用量。成员调用其余接口得到 `owner_only`（403）。
- 登录看 Google 给的 `hd`（管理这个账号的域名），不看邮箱后缀：用公司邮箱自己注册的普通 Google 账号不算公司的。
- 文件夹从服务器上删除后，成员电脑上已有的文件留着，设置里说明「不再和你共享」。
- 成员每 30 天要重新登录一次，这样离职后被停用的 Google 账号最迟 30 天失效。

## 冲突

一个人自己的几台设备，后写的覆盖先写的（[cloud-sync.md](cloud-sync.md) 6.5.1）。几个人共享的文件夹里不这样：两人改了同一处，一定留下冲突记录并显示提示条，由人来选。`Home::note_shared` 记下哪些文件夹是共享的。

同一个人的另一台设备在共享文件夹里也算「别人」，所以可能多看到一次提示条。服务器给的设备信息里没有是谁，要区分得先加上。

## 登录

服务器在 `/v1/status` 的 `server.google` 里说明客户端 ID 和域名。Quiet 只粘贴地址时先显示原来的「还差钥匙」，后台问到支持 Google 就换成「用 Google 登录」。之后和官方登录一样：系统浏览器 + PKCE + 本机回环地址，授权码交给**那台服务器**去换（客户端密钥只在服务器上）。

## 在成员的电脑上

桌面端的本地工作区照旧。工作区菜单（侧栏顶上、⌘⇧K）里列着还没在这台电脑上打开的公司工作区，点一下就打开；设置 › 同步里的「在这台电脑上打开」也一样：建一个同名的本地工作区（已有同名的就用它），文件夹下载到文稿里并放进去。之后它就是普通的本地工作区：成员可以改名、换颜色，主人后来加的文件夹会让按钮再出现一次。

## 在服务器自己的网页上

没登录时整个窗口就是登录页（`ui::own::site_page`）：用 Google 登录，主人的钥匙在一个链接后面；没有侧栏、设置和指南，也不能建文件夹。会话过期而这里还有没同步的副本时不盖住，好让人先把它们存下来。

- 侧栏顶上是工作区的标志和名字（`/v1/status` 的 `server.workspace`），没有上下箭头；点开是「设置」和「退出登录」（`spaces::server_menu`）。只有钥匙的服务器没有这一行。
- 里面的文件夹自己打开（`open_collections`），不用一个个点；这次访问里关掉的不再自己打开。
- 顶层文件夹在这里叫**合集**，图标也不同（`shared_store::is_collection`）：里面只有文档，文档套文档，没有「新建文件夹」；原来就有的子文件夹照常显示。
- 主人用 Google 登录后，服务器记下他的名字、邮箱和头像（`users` 里 `OWNER` 那一行），各处显示的就是他；只用钥匙登录过的显示服务器地址。
- 工作区的标志是 `/brand/logo.png`（`cloud/selfhost/docker/brand/`），没有就用首字母。

### 看到别人的改动有多快

- 实时连接带 `caps=peers`，服务器说有没有别的设备连着；有的时候，停笔 0.3 秒存盘，存盘 0.1 秒后上传（`sync-worker.js` 的 `SOON`），没有的时候照旧。
- 同一个浏览器的两个标签页是两台设备（`Quiet-Device`，`auth.ts` 的 `webDevice`），互相也收得到。
- 新建的合集：看得见的窗口每 3 秒问一次 `/v1/workspaces`（`spaces_tick`）。

## 实现

| 文件 | 内容 |
|---|---|
| `cloud/api/src/team.ts`、`cloud/migrations/0010_workspaces.sql`、`0011_workspace_everyone.sql` | 登录、权限、工作区接口 |
| `cloud/selfhost/docker/` | Docker 部署 |
| `crates/core/src/remote/cloud/{api,local,signin}.rs`、`remote/engine.rs` | 接口、共享文件夹的冲突规则 |
| `src/cloud/desktop.rs`（`google_here`） | 登录 |
| `src/cloud/ui/shared.rs` | 设置里的一组 |
| `src/spaces.rs`（`server_menu`）、`src/cloud/web.rs`（`open_collections`） | 网页上的工作区 |

检查：`cloud/test/team.test.ts`；`python3 tools/harness/shared_workspaces.py`（真的服务器和两台「电脑」，Google 是替身）。

## 没做

- 手机和命令行用 Google 登录自己的服务器。网页只在服务器自己的地址上能（`OWN=1 web/build-cloud.sh`，docker.md「On the web」），app.quiet.md 上不能。
- 只读成员、多个管理员、成员给文件夹改名和删除、只给一部分人看的文件夹。
- 登录的成员若已知道某份内容的哈希，能读到它，哪怕它只在删掉的文件夹里（文件按哈希存在主人名下）；猜不出内容。
