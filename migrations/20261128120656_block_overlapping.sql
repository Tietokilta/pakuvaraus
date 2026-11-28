ALTER TABLE reservations
    DROP CONSTRAINT block_overlapping_times;

ALTER TABLE reservations
    ADD CONSTRAINT block_overlapping_internal
    EXCLUDE USING gist (tstzrange(start_time, end_time, '[)') WITH &&)
    WHERE (internal AND NOT cancelled);

ALTER TABLE reservations
    ADD CONSTRAINT block_overlapping_external
    EXCLUDE USING gist (tstzrange(start_time, end_time, '[)') WITH &&)
    WHERE (NOT internal AND NOT cancelled);

CREATE FUNCTION reject_external_over_internal() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND
       (NEW.start_time, NEW.end_time, NEW.internal, NEW.cancelled)
       IS NOT DISTINCT FROM
       (OLD.start_time, OLD.end_time, OLD.internal, OLD.cancelled) THEN
        RETURN NEW;
    END IF;

    IF EXISTS (
        SELECT 1 FROM reservations r
        WHERE r.internal
          AND NOT r.cancelled
          AND r.id <> NEW.id
          AND tstzrange(r.start_time, r.end_time, '[)')
              && tstzrange(NEW.start_time, NEW.end_time, '[)')
    ) THEN
        RAISE EXCEPTION 'overlaps an internal reservation'
            USING ERRCODE = 'exclusion_violation',
                  CONSTRAINT = 'block_external_over_internal';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER reservations_external_and_internal
BEFORE INSERT OR UPDATE OF start_time, end_time, internal, cancelled
ON reservations
FOR EACH ROW
WHEN (NOT NEW.internal AND NOT NEW.cancelled)
EXECUTE FUNCTION reject_external_over_internal();