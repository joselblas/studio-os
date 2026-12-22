-- Repo instruction files read by the adapter were stored before categories existed.
UPDATE context_items SET category = 'instruction' WHERE kind = 'instruction' AND category = 'general';
