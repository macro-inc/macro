SET LOCAL lock_timeout = '2s';

-- A card's network (Visa, Mastercard, ...), read from its number when the
-- number is saved or first revealed, and the value version it was read from.
-- Readers show it only while that version is current. Not secret: it says at
-- most what the number's first digits do. Columns, not metadata JSON: deployed
-- binaries reject unknown metadata fields, and they leave these alone when
-- they save. A NULL brand passes the CHECK: NULL IN (...) is unknown, not
-- false, and the first clause pairs it with a NULL version. The CHECK is validated by the next migration without blocking
-- writes.
ALTER TABLE password_item_entities
    ADD COLUMN card_brand TEXT,
    ADD COLUMN card_brand_version INTEGER,
    ADD CONSTRAINT password_item_entities_card_brand_check CHECK (
        (card_brand IS NULL) = (card_brand_version IS NULL)
        AND card_brand IN (
            'visa','mastercard','american_express','discover','diners_club','jcb',
            'union_pay','maestro','mir','other'
        )
    ) NOT VALID;
