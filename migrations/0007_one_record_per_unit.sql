-- One record per unit. Registering a unit a second time used to leave its
-- old record behind, marked revoked, so the admin page listed the unit
-- twice. Of a unit's records, the one that still works is kept, or the
-- newest if none does. It takes over the others' check-in history, and the
-- others are deleted.
UPDATE device_telemetry
SET device_id = (
    SELECT keep.id FROM devices keep
    WHERE keep.mac = (SELECT mac FROM devices WHERE id = device_telemetry.device_id)
    ORDER BY (keep.state = 'revoked'), keep.id DESC
    LIMIT 1
);

DELETE FROM devices
WHERE id != (
    SELECT keep.id FROM devices keep
    WHERE keep.mac = devices.mac
    ORDER BY (keep.state = 'revoked'), keep.id DESC
    LIMIT 1
);
