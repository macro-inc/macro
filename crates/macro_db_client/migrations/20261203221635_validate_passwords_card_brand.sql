SET LOCAL lock_timeout = '2s';

-- Separate from the column change so validation takes only a
-- SHARE UPDATE EXCLUSIVE lock and does not block concurrent item writes.
ALTER TABLE password_item_entities VALIDATE CONSTRAINT password_item_entities_card_brand_check;
