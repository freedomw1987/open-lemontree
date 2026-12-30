//! Plugin token scope 白名單及與核心 RBAC 的最小映射。

use std::collections::HashSet;

pub const PLUGIN_SCOPES: &[&str] = &[
    "catalog:read",
    "catalog:custom_fields:write",
    "orders:read",
    "accounting:post",
];

pub fn permissions_for_scopes(scopes: &[String]) -> Result<HashSet<String>, &'static str> {
    if scopes.is_empty() {
        return Err("at least one scope is required");
    }
    let mut permissions = HashSet::new();
    for scope in scopes {
        match scope.as_str() {
            "catalog:read" => {
                permissions.extend(
                    ["product:read", "client:read", "custom_field:read"].map(str::to_string),
                );
            }
            "catalog:custom_fields:write" => {
                permissions.extend(["product:write", "client:write"].map(str::to_string));
            }
            "orders:read" => {
                permissions.insert("pos:read".to_string());
            }
            "accounting:post" => {
                permissions.insert("accounting:post".to_string());
            }
            _ => return Err("unknown plugin scope"),
        }
    }
    Ok(permissions)
}
