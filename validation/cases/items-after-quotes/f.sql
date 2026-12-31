SELECT $$it's$$;
-- <tyr-item id="0000000b-0000-4000-8000-0000000000e1" type="req">
-- After a string between dollars
-- </tyr-item>
CREATE FUNCTION f() RETURNS text AS $f$
BEGIN
  -- <tyr-item id="0000000c-0000-4000-8000-0000000000e1" type="req">
  -- In the body of a function
  -- </tyr-item>
  RETURN $q$it's
  -- <tyr-item id="made-up" type="req">
$q$;
END $f$ LANGUAGE plpgsql;
-- <tyr-item id="0000000d-0000-4000-8000-0000000000e1" type="req">
-- After the function
-- </tyr-item>
EXECUTE IMMEDIATE -- the block
$$
BEGIN
  -- <tyr-item id="00000010-0000-4000-8000-0000000000e1" type="req">In a block below a comment</tyr-item>
END; $$;
