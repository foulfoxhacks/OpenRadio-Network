-- PostgreSQL cannot drop an enum value; 0001 down drops the whole type.
-- Systems still using it must be reassigned before this runs.
DELETE FROM protocols WHERE code = 'unknown';
