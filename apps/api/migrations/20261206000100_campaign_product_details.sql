-- Campaign product details (C8 follow-up to C7): what creators get from a barter or
-- paid + product campaign, with the same rule as offers.

ALTER TABLE campaigns ADD COLUMN product_details text;

-- Campaigns posted before this column described the product in their description.
UPDATE campaigns
SET product_details = left(description, 500)
WHERE compensation <> 'paid' AND product_details IS NULL;

ALTER TABLE campaigns
    ADD CONSTRAINT campaigns_product_details_length CHECK (char_length(product_details) <= 500),
    -- Required (not blank) for barter and paid + product, absent for paid.
    ADD CONSTRAINT campaigns_product_details_matches_compensation CHECK (
        CASE compensation
            WHEN 'paid' THEN product_details IS NULL
            ELSE product_details IS NOT NULL AND btrim(product_details) <> ''
        END
    );
