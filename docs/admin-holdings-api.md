# 后台持仓基金统计接口

## 用途

供 `fundadmin` 后台的「持仓基金」列表和持有人详情页面调用。统计只读取用户主动同步到服务端的看板，不包含浏览器本地未同步草稿；只统计 `app_users` 中状态正常的账号，匿名会话不纳入。

接口监听在 `127.0.0.1:$FUNDDESK_INTERNAL_PORT`（默认 `8789`），不经过公网。调用方必须携带现有内部管理接口要求的 `x-internal-token`、`x-internal-actor`、`x-internal-timestamp`、`x-internal-nonce` 和 `x-internal-signature`。

## 接口

### `GET /internal/admin/holdings/funds`

返回全部持仓基金汇总，按基金代码升序：

```json
{
  "funds": [
    {
      "code": "000001",
      "name": "示例基金A",
      "holderCount": 2,
      "totalShares": 3000,
      "totalValue": 123.45,
      "totalCost": 370
    }
  ],
  "holderCount": 12,
  "syncedAt": "2026-12-12 20:00:00"
}
```

- `holderCount`：持有该基金且份额大于 0 的账号数。
- `totalShares`：这些账号的持有份额之和。
- `totalValue`：按每个账号看板中最新可用净值计算的持仓市值之和；全部持有人都缺少净值时为 `null`。
- `totalCost`：按份额 × 每份成本计算的持仓成本之和；全部持有人都没有成本时为 `null`。
- 顶层 `holderCount` 为已同步看板的账号数，包括当前没有有效持仓的账号；`syncedAt` 为接口生成时间。

### `GET /internal/admin/holdings/fund/{code}`

`code` 为六位基金代码，返回该基金的汇总和持有人明细：

```json
{
  "fund": {
    "code": "000001",
    "name": "示例基金A",
    "holderCount": 2,
    "totalShares": 3000,
    "totalValue": 123.45,
    "totalCost": 370
  },
  "holders": [
    {
      "userId": 1,
      "phone": "138****0001",
      "shares": 1000,
      "value": 123.45,
      "cost": 120,
      "syncedAt": "2026-12-12 19:00:00"
    }
  ]
}
```

持有人按金额从高到低排序；金额缺失时按成本排序。`phone` 在 `fundadmin` 展示层建议继续按后台既有规则脱敏。

内部管理签名沿用现有算法：用 `FUNDDESK_AUTH_SECRET` 对下面四行做 HMAC-SHA256，结果转十六进制小写并放入 `x-internal-signature`：

```text
funddesk-internal-actor-v1
<x-internal-actor>
<x-internal-timestamp>
<x-internal-nonce>
```

`x-internal-token` 使用 `FUNDDESK_INTERNAL_TOKEN`；时间戳为 Unix 秒，与服务器时间相差不得超过 5 分钟；nonce 至少 16 个字符且不可重复。

## 部署与验收

1. 重新编译 `funddesk-webserve`，替换线上 `bin/funddesk-webserve` 后重启服务；这两个接口无需新增数据库表。
2. 用现有内部管理签名工具调用两个接口，确认返回 `200`。
3. 核对一个已同步账号：列表中的份额、市值、成本应与该账号看板中的数值一致；详情中应只出现份额大于 0 的基金。
4. 未同步的新注册账号、停用账号和匿名 token 不应出现在统计中。
