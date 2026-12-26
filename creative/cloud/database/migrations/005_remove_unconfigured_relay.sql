UPDATE settings
SET data = jsonb_set(data, '{text}', (data->'text') - ARRAY['baseUrl', 'model', 'protocol']::text[])
WHERE id = 'main'
  AND data #>> '{text,baseUrl}' = 'https://api.liu-dada.com/v1'
  AND data #>> '{text,model}' = 'gpt-6.1-sol'
  AND coalesce(data #>> '{text,apiKey}', '') = '';
