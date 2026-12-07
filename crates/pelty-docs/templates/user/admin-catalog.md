# Products and orders

{{nav:admin:products}}

## Products and pricing

Products belong to a product group, which is how the store organises them (`/store/{group}` in the client area). Each product has a status, a sort order, optional **Featured** flag (shown first on the storefront and order forms), optional stock (`stock_enabled`, `stock_qty`, `allow_backorder`) and an optional provisioning module with its module settings.

Prices are set per currency and billing cycle. The cycles are `monthly`, `quarterly`, `semiannual`, `annual`, `biennial`, `triennial` and `one_time`. Currencies are enabled in Admin → Billing → **Currencies**; at least one must be enabled before the store can sell.

Bundles combine products, order forms give a product group its own order page, and **Usage metrics** bill metered usage. Metrics are scoped per product (key, unit price, included quantity, optional module source). The `usage.bill` task runs hourly; staff can also sample modules and bill ended periods from Admin → Products & services → **Usage metrics**. Clients only see the Usage action on metered services.

## Orders

A client order creates an order, its services and the first invoice. Orders can be approved automatically by rules evaluated when the order is created or its invoice is paid; otherwise staff accept them in Admin → Products & services → **Orders**. Fraud screening runs on new orders: scores from the built-in rules and fraud addons add up, and Admin → Security → **Fraud** sets the accept / review / reject thresholds. A fraud check that fails is ignored, so an outage never blocks sales.

On the admin order page, staff can keep an **internal notes** timeline (`POST /api/v1/admin/orders/{id}/notes`, also listed on the order detail and via `GET …/notes`). Notes are staff-only: the client order page and headless order status never include them. Each note is audited as `order.note_added` and emits the same domain event.

## Cancellations

Clients request cancellation from the service page (immediately or at the end of the billing period). Requests appear in Admin → Products & services → **Cancellations**.
