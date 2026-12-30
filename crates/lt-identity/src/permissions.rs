//! 權限碼矩陣單一真相；API metadata、中介層與前端皆由此清單衍生。

use serde::Serialize;
use utoipa::ToSchema;

/// 一個權限碼及其模組歸屬。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PermissionDefinition {
    pub code: &'static str,
    pub label: &'static str,
}

/// 六大業務模組權限群組。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PermissionGroup {
    pub module: &'static str,
    pub label: &'static str,
    pub permissions: Vec<PermissionDefinition>,
}

type PermissionTuple = (&'static str, &'static str);
type PermissionGroupTuple = (&'static str, &'static str, &'static [PermissionTuple]);

/// 與設計原型一致的六組權限碼。
pub const PERMISSION_GROUPS: [PermissionGroupTuple; 6] = [
    (
        "M03",
        "商品與客戶",
        &[
            ("product:read", "查看商品"),
            ("product:write", "管理商品"),
            ("client:read", "查看客戶"),
            ("client:write", "管理客戶"),
            ("custom_field:read", "查看自定義欄位 Schema"),
            ("custom_field:write", "管理自定義欄位 Schema"),
            ("data:import", "乾跑與匯入主數據及期初庫存"),
            ("data:export", "匯出主數據及當前庫存"),
        ],
    ),
    (
        "M04",
        "倉存與調貨",
        &[
            ("stock:read", "查看庫存"),
            ("stock:adjust", "入出庫與盤點調整"),
            ("stock:transfer", "跨倉調貨"),
        ],
    ),
    (
        "M09",
        "供應商與採購",
        &[
            ("purchasing:manage", "管理供應商"),
            ("purchasing:receive", "採購收貨"),
            ("purchasing:return", "採購退貨"),
            ("purchasing:read", "查看供應商與採購"),
        ],
    ),
    (
        "M05",
        "會計複式帳本",
        &[
            ("accounting:read", "查看帳本"),
            ("accounting:post", "記帳"),
            ("accounting:manage", "管理會計科目"),
        ],
    ),
    (
        "M06",
        "門店 POS",
        &[
            ("pos:create", "建立銷售單"),
            ("pos:refund", "辦理退貨"),
            ("pos:read", "查看 POS 商品與訂單"),
            ("pos:day_close", "查看與列印日結單"),
        ],
    ),
    (
        "M02/M07/M08",
        "系統、插件與運維",
        &[
            ("identity:manage", "管理員工與權限"),
            ("plugin:read", "查看插件與 Webhook 投遞"),
            ("plugin:manage", "管理插件"),
            ("ops:read", "查看運維診斷與企業狀態"),
            ("audit:read", "查詢不可管改 Audit Log"),
            ("audit:export", "匯出不可管改 Audit Log"),
        ],
    ),
];

/// 提供 API／前端共用的權限 metadata。
pub fn catalog() -> Vec<PermissionGroup> {
    PERMISSION_GROUPS
        .iter()
        .map(|(module, label, permissions)| PermissionGroup {
            module,
            label,
            permissions: permissions
                .iter()
                .map(|(code, label)| PermissionDefinition { code, label })
                .collect(),
        })
        .collect()
}

/// 只允許集中定義內的權限碼落庫。
pub fn is_known(code: &str) -> bool {
    PERMISSION_GROUPS
        .iter()
        .any(|(_, _, permissions)| permissions.iter().any(|(known, _)| *known == code))
}
