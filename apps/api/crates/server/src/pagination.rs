//! `Page<T>`: the one paginated response shape (SPEC §0), reused by every list.

use domain::pagination::PageRequest;
use serde::Serialize;
use utoipa::ToSchema;

/// One page of results. `page` and `per_page` echo the request (after defaults);
/// `total` counts every match, so `ceil(total / per_page)` is the page count.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// 1-based.
    #[schema(minimum = 1, example = 1)]
    pub page: u32,
    #[schema(minimum = 1, maximum = 50, example = 20)]
    pub per_page: u32,
    #[schema(minimum = 0, example = 42)]
    pub total: i64,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, request: PageRequest, total: i64) -> Self {
        Self {
            items,
            page: request.page,
            per_page: request.per_page,
            total,
        }
    }
}
