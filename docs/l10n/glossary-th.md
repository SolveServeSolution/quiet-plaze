# Thai (th) glossary

Reference for translating Quiet's interface into Thai (the ไทย column of `src/l10n/strings/`). New strings follow this table. Sources, in order of priority: the Thai macOS and Google Workspace interfaces (menus *ไฟล์ / แก้ไข / มุมมอง / หน้าต่าง / ช่วยเหลือ*, *คัดลอก / วาง*, *ถังขยะ*, *การตั้งค่า*), then Microsoft Office in Thai.

## Conventions

| Topic | Rule |
|---|---|
| Person | **คุณ** when the user must be addressed (*คลังของคุณ*); most strings leave the pronoun out. |
| Politeness | Neutral written Thai. No *ครับ / ค่ะ*, no *กรุณา*; *โปรด* for retry phrases only (*โปรดลองอีกครั้ง*). |
| Mood | Buttons and menu items: a bare verb or noun (*บันทึก*, *ย้ายไปถังขยะ*, *โหมดอ่าน*). Placeholders: a bare verb (*ป้อนชื่อเรื่อง*). |
| Punctuation | No full stop. A space separates sentences and clauses, never a comma or semicolon; commas only between Latin names (*iCloud, Git หรือ Syncthing*). A colon has a space after it and none before. No space between *ๆ* and its word (*อื่นๆ*). Names and labels in curly quotes “…”; menu paths use ›: *การตั้งค่า › ซิงค์*. |
| Spaces | One space around Latin words and numbers inside Thai (*ลบหลังจาก 30 วัน*). Keep the trailing or leading space of fragments that are joined. |
| Questions | End in *หรือไม่*, without a question mark: *ลบถาวรหรือไม่*. |
| Failures | *verb + ไม่ได้* (*บันทึกไม่ได้: {}*) or *verb + ไม่สำเร็จ* for an action that ran and failed (*ส่งออกไม่สำเร็จ*). |
| Success toasts | *verb + แล้ว*: *คัดลอกแล้ว*, *ย้ายไปถังขยะแล้ว*. |
| Plurals | Thai has only the CLDR `other` form: write `{n}` / `{}` directly, never a plural block. The number goes before its unit (*{} ไฟล์*, *{} รายการ*). |
| Dates | Day first, in the common era: `{d}/{mo}/{y}`, `{d}/{mo}`. Weekdays *วันจันทร์ … วันอาทิตย์*, short *จ. … อา.* |
| Keys | *Enter*, *Esc*, *Backspace*, *Space* and ⌘⇧⌥⌃ as they are. |
| Product | **Quiet**, *Quiet Sync*, Markdown, DocxXML, CSV, iCloud Drive, SiYuan, Obsidian, Vim mode names (Normal, Insert, Visual) and Excalidraw stay in Latin letters. |

## Terms

| 中文 | English | ไทย |
|---|---|---|
| 文档 / 笔记 | document / note | เอกสาร / โน้ต |
| 快速笔记 | quick note | โน้ตด่วน |
| 文件夹 / 子文件夹 | folder / subfolder | โฟลเดอร์ / โฟลเดอร์ย่อย |
| 文档库 | library | คลัง |
| 素材库 (board) | shape library | คลังชิ้นงาน |
| 工作区 / 合集 | workspace / collection | เวิร์กสเปซ / คอลเลกชัน |
| 侧栏 / 大纲 | sidebar / outline | แถบด้านข้าง / โครงร่าง |
| 回收站 / 彻底删除 | Trash / delete permanently | ถังขยะ / ลบถาวร |
| 删除 / 移除 | delete / remove (from a list) | ลบ / เอาออก |
| 恢复 / 撤销 / 重做 | restore / undo / redo | กู้คืน / เลิกทำ / ทำซ้ำ |
| 置顶 / 取消置顶 | pin / unpin | ปักหมุด / เลิกปักหมุด |
| 块 / 高亮块 / 引用 | block / callout / quote | บล็อก / กล่องเน้นข้อความ / คำพูดอ้างอิง |
| 标题 (heading, title) | heading, title | หัวเรื่อง / ชื่อเรื่อง |
| 画板 / 画布 | board / canvas | บอร์ด / แคนวาส |
| 数据库 / 数据表 | database / data table | ฐานข้อมูล / ตารางข้อมูล |
| 记录 / 字段 / 视图 | record / field / view | ระเบียน / ฟิลด์ / มุมมอง |
| 看板 / 甘特图 / 时间线 | kanban / Gantt / timeline | คัมบัง / แกนต์ / ไทม์ไลน์ |
| 评论 / 回复 | comment / reply | ความคิดเห็น / การตอบกลับ |
| 解决 / 未解决 | resolve / open (comments) | ปิดประเด็น / ยังเปิดอยู่ |
| 云端 / 同步 | cloud / sync | คลาวด์ / ซิงค์ |
| 登录 / 退出登录 | sign in / sign out | ลงชื่อเข้าใช้ / ออกจากระบบ |
| 密钥 / 恢复码 / 令牌 | key / recovery code / token | คีย์ / รหัสกู้คืน / โทเค็น |
| 所有者 / 管理员 / 成员 / 只读成员 | owner / admin / member / viewer | เจ้าของ / ผู้ดูแล / สมาชิก / ผู้ดู |
| 可编辑 / 可查看 / 不可见 | can edit / can view / no access | แก้ไขได้ / ดูได้ / ไม่มีสิทธิ์ |
| 版本历史 | version history | ประวัติเวอร์ชัน |
| 快捷键 | shortcut | ปุ่มลัด |
| 线索 / 商机 / 报价 | lead / deal / quotation | ลีด / ดีล / ใบเสนอราคา |
| 订单 / 发票 / 收款 / 费用 | order / invoice / payment / expense | คำสั่งซื้อ / ใบแจ้งหนี้ / การรับชำระ / ค่าใช้จ่าย |
