UPDATE songs SET rating = CASE WHEN id % 5 = 0 THEN 1.0 WHEN id % 5 = 1 THEN 0.8 WHEN id % 7 = 0 THEN 0.6 ELSE -1 END;
UPDATE songs SET playcount = (id * 7) % 23, skipcount = (id % 4) WHERE id % 3 != 0;
UPDATE songs SET playcount = 0, skipcount = 0 WHERE id % 3 = 0;
DELETE FROM play_history;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < 420)
INSERT INTO play_history (context_type, song_id, played_at)
SELECT 'song', (SELECT id FROM songs WHERE id % 3 != 0 ORDER BY (id * 2654435761 + i * 40503) % 1009 LIMIT 1),
       CAST(strftime('%s','now') AS INTEGER) - (i * 7919) % (60*86400) FROM n;
UPDATE songs SET lastplayed = (SELECT MAX(played_at) FROM play_history h WHERE h.song_id = songs.id);
UPDATE songs SET playcount = (SELECT COUNT(*) FROM play_history h WHERE h.song_id = songs.id) + playcount/3 WHERE id % 3 != 0;
