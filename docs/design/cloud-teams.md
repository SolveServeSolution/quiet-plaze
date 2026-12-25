# 自己的服务器上的共享工作区

状态：已实现（2026-12-25），桌面端。服务器本身见 [cloud-self-host.md](cloud-self-host.md)，用 Docker 部署见 [docs/selfhost/docker.md](../selfhost/docker.md)，这台电脑上的工作区见 [spaces.md](spaces.md)。

## 规则

- 两种人：**主人**（有服务器钥匙的，或 `OWNER_EMAIL` 用 Google 登录的）和**成员**（公司域名下的任何 Google 账号）。没有只读。
- 服务器上的文件夹都属于主人。**共享工作区**是其中几个文件夹加上几个人的邮箱；成员能读写这些文件夹，别的一概看不到（当作不存在，404）。
- 只有主人能建、改、停止共享，能建和删文件夹，能换钥匙、看用量。成员调用其余接口得到 `owner_only`（403）。
- 登录看 Google 给的 `hd`（管理这个账号的域名），不看邮箱后缀：用公司邮箱自己注册的普通 Google 账号不算公司的。
- 把人或文件夹移出工作区马上生效，开着的实时连接也断开。成员电脑上已有的文件留着，设置里说明「不再和你共享」。
- 成员每 30 天要重新登录一次，这样离职后被停用的 Google 账号最迟 30 天失效。

## 冲突

一个人自己的几台设备，后写的覆盖先写的（[cloud-sync.md](cloud-sync.md) 6.5.1）。几个人共享的文件夹里不这样：两人改了同一处，一定留下冲突记录并显示提示条，由人来选。`Home::note_shared` 记下哪些文件夹是共享的。

同一个人的另一台设备在共享文件夹里也算「别人」，所以可能多看到一次提示条。服务器给的设备信息里没有是谁，要区分得先加上。

## 登录

服务器在 `/v1/status` 的 `server.google` 里说明客户端 ID 和域名。Quiet 只粘贴地址时先显示原来的「还差钥匙」，后台问到支持 Google 就换成「用 Google 登录」。之后和官方登录一样：系统浏览器 + PKCE + 本机回环地址，授权码交给**那台服务器**去换（客户端密钥只在服务器上）。

## 在成员的电脑上

「在这台电脑上打开」建一个同名的本地工作区（已有同名的就用它），文件夹下载到文稿里并放进去。之后它就是普通的本地工作区：成员可以改名、换颜色，主人后来加的文件夹会让按钮再出现一次。

## 实现

| 文件 | 内容 |
|---|---|
| `cloud/api/src/team.ts`、`cloud/migrations/0010_workspaces.sql` | 登录、权限、工作区接口 |
| `cloud/selfhost/docker/` | Docker 部署 |
| `crates/core/src/remote/cloud/{api,local,signin}.rs`、`remote/engine.rs` | 接口、共享文件夹的冲突规则 |
| `src/cloud/desktop.rs`（`google_here`、`share`、`unshare`） | 登录和操作 |
| `src/cloud/ui/shared.rs` | 设置里的一组和对话框 |

检查：`cloud/test/team.test.ts`；`python3 tools/harness/shared_workspaces.py`（真的服务器和两台「电脑」，Google 是替身）。

## 没做

- 手机、网页和命令行用 Google 登录自己的服务器。
- 只读成员、多个管理员、成员建文件夹。
- 登录的成员若已知道某份内容的哈希，能试出主人是否存过同样的内容（文件按哈希存在主人名下）；猜不出内容。
