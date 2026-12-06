-- Agent values go with the property. Team and personal properties renamed
-- from Agent keep their " (custom)" names.
DELETE FROM entity_properties
WHERE property_definition_id = '00000001-0000-0000-0000-000000000017';

DELETE FROM property_definitions
WHERE id = '00000001-0000-0000-0000-000000000017';
