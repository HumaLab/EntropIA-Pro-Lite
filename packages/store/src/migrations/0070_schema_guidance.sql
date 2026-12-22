ALTER TABLE extraction_schemas ADD COLUMN clarifications TEXT;
ALTER TABLE extraction_schemas ADD COLUMN output_example_json TEXT;
ALTER TABLE extraction_schema_versions ADD COLUMN clarifications TEXT;
ALTER TABLE extraction_schema_versions ADD COLUMN output_example_json TEXT;
