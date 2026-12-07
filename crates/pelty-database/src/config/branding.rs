//! Invoice branding shown on PDF invoices.
use crate::settings;
use pelty_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

pub const KEY: &str = "billing.invoice_branding";

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct InvoiceBranding {
    /// Seller name; empty = the site name.
    pub company_name: String,
    /// Seller address, one line per row.
    pub address: String,
    /// Seller tax / VAT id.
    pub tax_id: String,
    /// Small print at the bottom of each page (bank details, terms…).
    pub footer: String,
    /// Accent colour as `#rrggbb`; empty = neutral.
    pub accent: String,
    /// Optional custom diagonal PDF stamp (e.g. COPY); empty = use status stamp when enabled.
    pub watermark: String,
    /// WHMCS-parity: stamp PAID / DRAFT / VOID / REFUNDED from invoice status when
    /// [`Self::watermark`] is empty.
    #[serde(default = "default_true")]
    pub status_watermarks: bool,
}

impl Default for InvoiceBranding {
    fn default() -> Self {
        Self {
            company_name: String::new(),
            address: String::new(),
            tax_id: String::new(),
            footer: String::new(),
            accent: String::new(),
            watermark: String::new(),
            status_watermarks: true,
        }
    }
}

impl InvoiceBranding {
    pub fn normalized(mut self) -> Result<Self, &'static str> {
        for (v, max) in [
            (&mut self.company_name, 200),
            (&mut self.tax_id, 100),
            (&mut self.address, 1000),
            (&mut self.footer, 1000),
            (&mut self.watermark, 40),
        ] {
            *v = v.trim().to_string();
            if v.chars().count() > max {
                return Err("error.field_too_long");
            }
        }
        // Collapse internal whitespace; strip control characters.
        self.watermark = self
            .watermark
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        self.accent = self.accent.trim().to_ascii_lowercase();
        if !self.accent.is_empty() && self.rgb().is_none() {
            return Err("error.invalid_color");
        }
        Ok(self)
    }

    /// Diagonal stamp for an invoice PDF: custom text wins; else status when enabled.
    pub fn invoice_watermark(&self, status: &str, finalized: bool) -> Option<String> {
        if !self.watermark.is_empty() {
            return Some(self.watermark.clone());
        }
        if !self.status_watermarks {
            return None;
        }
        let label = match status {
            "paid" => "PAID",
            "void" => "VOID",
            "refunded" => "REFUNDED",
            "draft" => "DRAFT",
            // Unfinalized unpaid drafts still use status=draft in some paths; treat
            // finalized unpaid as no stamp (WHMCS leaves open invoices unmarked).
            _ if !finalized => "DRAFT",
            _ => return None,
        };
        Some(label.into())
    }

    /// Accent as 0..1 RGB.
    pub fn rgb(&self) -> Option<(f32, f32, f32)> {
        let h = self.accent.strip_prefix('#')?;
        if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let c = |i: usize| {
            u8::from_str_radix(&h[i..i + 2], 16)
                .ok()
                .map(|v| f32::from(v) / 255.0)
        };
        Some((c(0)?, c(2)?, c(4)?))
    }
}

pub async fn get(pool: &PgPool) -> AppResult<InvoiceBranding> {
    Ok(settings::get(pool, KEY)
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default())
}

pub async fn put(pool: &PgPool, b: &InvoiceBranding) -> AppResult<()> {
    settings::set(
        pool,
        KEY,
        serde_json::to_value(b).map_err(|e| AppError::Internal(e.to_string()))?,
    )
    .await
}

/// Display exponent of a currency (2 if unknown).
pub async fn exponent(pool: &PgPool, currency: &str) -> AppResult<u32> {
    let e: Option<i16> = sqlx::query_scalar("SELECT exponent FROM currencies WHERE code = $1")
        .bind(currency)
        .fetch_optional(pool)
        .await
        .map_err(crate::db_err)?;
    Ok(e.map_or(2, |e| e.max(0) as u32))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accent_validation() {
        let b = InvoiceBranding {
            accent: " #1E40AF ".into(),
            ..Default::default()
        }
        .normalized()
        .unwrap();
        assert_eq!(b.accent, "#1e40af");
        assert!(b.rgb().is_some());
        assert!(InvoiceBranding {
            accent: "blue".into(),
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(InvoiceBranding {
            accent: "#12345g".into(),
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(InvoiceBranding {
            company_name: "x".repeat(201),
            ..Default::default()
        }
        .normalized()
        .is_err());
        let w = InvoiceBranding {
            watermark: "  PAID\t  ".into(),
            ..Default::default()
        }
        .normalized()
        .unwrap();
        assert_eq!(w.watermark, "PAID");
        assert!(InvoiceBranding {
            watermark: "x".repeat(41),
            ..Default::default()
        }
        .normalized()
        .is_err());
        assert!(InvoiceBranding::default().status_watermarks);
        assert_eq!(
            InvoiceBranding::default()
                .invoice_watermark("paid", true)
                .as_deref(),
            Some("PAID")
        );
        assert_eq!(
            InvoiceBranding {
                watermark: "COPY".into(),
                ..Default::default()
            }
            .invoice_watermark("paid", true)
            .as_deref(),
            Some("COPY")
        );
        assert!(InvoiceBranding {
            status_watermarks: false,
            ..Default::default()
        }
        .invoice_watermark("paid", true)
        .is_none());
        assert!(InvoiceBranding::default()
            .invoice_watermark("unpaid", true)
            .is_none());
    }
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
    /// When false, line notes stay on admin/PDF for staff but are hidden from the client area and client PDF.
    pub show_line_notes_client: bool,
