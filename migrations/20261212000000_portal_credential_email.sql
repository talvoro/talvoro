-- Backfill the email binding for existing portal credentials under forced row-level security.
SET LOCAL talvoro.system_access = 'on';

ALTER TABLE portal_links ADD COLUMN email_sha256 bytea;
ALTER TABLE portal_sessions ADD COLUMN email_sha256 bytea;

UPDATE portal_links AS l
SET email_sha256 = sha256(convert_to(c.email, 'UTF8'))
FROM candidates AS c
WHERE c.organization_id = l.organization_id AND c.business_unit_id = l.business_unit_id
  AND c.id = l.candidate_id;

UPDATE portal_sessions AS s
SET email_sha256 = sha256(convert_to(c.email, 'UTF8'))
FROM candidates AS c
WHERE c.organization_id = s.organization_id AND c.business_unit_id = s.business_unit_id
  AND c.id = s.candidate_id;

-- A candidate without an email has no address to bind a credential to.
DELETE FROM portal_links WHERE email_sha256 IS NULL;
DELETE FROM portal_sessions WHERE email_sha256 IS NULL;

ALTER TABLE portal_links ALTER COLUMN email_sha256 SET NOT NULL,
    ADD CHECK (octet_length(email_sha256) = 32);
ALTER TABLE portal_sessions ALTER COLUMN email_sha256 SET NOT NULL,
    ADD CHECK (octet_length(email_sha256) = 32);
