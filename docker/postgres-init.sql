-- The identity provider keeps its tables in schema "auth", under its own role; the api never reads them.
CREATE ROLE inmargin_auth LOGIN PASSWORD 'inmargin_auth';
CREATE SCHEMA auth AUTHORIZATION inmargin_auth;
ALTER ROLE inmargin_auth SET search_path = auth;
REVOKE ALL ON SCHEMA public FROM inmargin_auth;
