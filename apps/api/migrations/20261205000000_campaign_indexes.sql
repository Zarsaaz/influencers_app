-- C7 campaigns and applications: indexes and a guard (SPEC §3, §9).

-- `GET /campaigns` for creators: `status = 'open' AND deadline >= today`, filtered by
-- niche and city, sorted by deadline or newest.
CREATE INDEX campaigns_status_deadline_idx ON campaigns (status, deadline);
CREATE INDEX campaigns_niche_idx ON campaigns (niche);
CREATE INDEX campaigns_city_idx ON campaigns (city);

-- An offer comes from at most one application.
CREATE UNIQUE INDEX applications_deal_id_key ON applications (deal_id)
    WHERE deal_id IS NOT NULL;
