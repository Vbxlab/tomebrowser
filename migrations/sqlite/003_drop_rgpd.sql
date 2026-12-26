-- 003_drop_rgpd — suppression du champ de consentement RGPD (données user non stockées)
ALTER TABLE users DROP COLUMN rgpd_consent_at;
