-- Counts only images still in place; one image left is no longer a group.
SELECT group_id, COUNT(*) AS file_count, SUM(files.logical_bytes) AS group_bytes
FROM similar_image_groups
JOIN similar_image_members USING (scan_id, group_id)
JOIN files USING (scan_id, path_key)
WHERE similar_image_groups.scan_id = :scan_id
  AND files.path_key NOT IN (SELECT source_key FROM cleanup_items
       WHERE state IN ('moving', 'trashed', 'restoring')
         AND updated_unix_ms >= (SELECT started_unix_ms FROM scans WHERE id = :scan_id))
GROUP BY group_id
HAVING COUNT(*) > 1
   -- A search keeps groups with at least one matching path.
   AND (:search = '' OR SUM(instr(lower(display_path), lower(:search)) > 0) > 0)
ORDER BY group_bytes DESC, group_id
LIMIT :limit OFFSET :offset;
