ALTER TABLE extractions ADD COLUMN edited_by_hand_at INTEGER;

UPDATE extractions
SET edited_by_hand_at = (
  SELECT CASE WHEN process = 'text_edit' THEN created_at END
  FROM asset_process_events
  WHERE asset_id = extractions.asset_id
    AND process IN ('text_edit', 'ocr', 'ocr_correction', 'ocr_restore', 'layout_box_ocr', 'text_replace')
  ORDER BY created_at DESC, rowid DESC
  LIMIT 1
);
