-- Items moved to the Trash after this scan began are gone, so they are left out.
SELECT files.path_key, display_path, logical_bytes, created_unix_seconds,
       created_subsec_nanos, modified_unix_seconds, modified_subsec_nanos, read_only,
       difference_hash, distance
FROM similar_image_members
JOIN files USING (scan_id, path_key)
WHERE similar_image_members.scan_id = :scan_id AND group_id = :group_id
  AND files.path_key NOT IN (SELECT source_key FROM cleanup_items
       WHERE state IN ('moving', 'trashed', 'restoring')
         AND updated_unix_ms >= (SELECT started_unix_ms FROM scans WHERE id = :scan_id))
ORDER BY position
LIMIT :limit;
