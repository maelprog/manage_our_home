-- #1040: the reading of a till receipt (`POST /groups/{id}/receipts`) is
-- capped per member (`receipts::routes::RATE`, user's decision of
-- 2026-11-28: 10 an hour), counted in `rate_limit_log` like the recipe
-- import (`0029_rate_limits.sql`): same table, same advisory lock, same
-- database clock. The member's id is stored as the HMAC pseudonym the other
-- limits use (`Pseudonyms::limit`, under the label `receipt_upload`).
--
-- Only the list of kinds the table accepts changes.
ALTER TABLE rate_limit_log DROP CONSTRAINT rate_limit_log_kind_check;
ALTER TABLE rate_limit_log ADD CONSTRAINT rate_limit_log_kind_check
    CHECK (kind IN ('recipe_import', 'openfoodfacts', 'account_exists_notice', 'google_sign_in',
                    'library_read', 'library_publish', 'library_report', 'receipt_upload'));
