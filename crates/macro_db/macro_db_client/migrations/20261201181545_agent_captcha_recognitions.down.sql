DELETE FROM ai_pricing
WHERE model IN (
    'capsolver-recaptcha-classification',
    'capsolver-vision-engine',
    'capsolver-image-to-text'
);
DROP TABLE agent_captcha_recognitions;
ALTER TABLE agent_captcha_runs DROP COLUMN recognitions_used;
