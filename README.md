# Pakuvaraus

## Developing

1. Create an .env file. You can use [.env.example](./.env.example) file as a reference:

```sh
cp .env.example .env
```

The following parameters are required: `DATABASE_URL`, `EMAIL_ENABLED`, `APPROVER_EMAIL`.

2. Start the Postgres database

You can use docker compose ([docker-compose.yml](./docker-compose.yml)):

```sh
docker compose up
```

Or run docker directly:
```
docker run --name postgres -e POSTGRES_PASSWORD=password123 -p 5432:5432 -d postgres
```

3. Run the migrations

This will connect to the database set in `DATABASE_URL`. At build time, sqlx will validate the queries against the database.

```sh
# install sqlx-cli
cargo install sqlx-cli --no-default-features --features native-tls,postgres

sqlx database create
sqlx migrate run
```

4. Start the application

```sh
cargo run
```

The web UI is available at http://127.0.0.1:3000/login

Default username: `test-user`, default password: `pass123`

## API

The public API's OpenAPI spec is generated from the handlers. The server serves it at `/openapi.json`, and `nix build .#openapi-spec` builds it. A typed TypeScript client generated from it is in [client/](./client/README.md).

Example using powershell

```powershell
$body = @{
    full_name = "Test name 1"
    address = "Konemiehentie 2"
    email = "test@example.com"
    phone_number = "040 1234567"
    start_time = "2025-10-20T10:00:00.000000Z"
    end_time = "2025-10-20T12:00:00.000000Z"
    internal = $true
    used_outside_finland = $false
}

Invoke-RestMethod -Uri http://127.0.0.1:3000/reservations -Method Post -ContentType "application/json" -Body ($body | ConvertTo-Json)

Invoke-RestMethod -Uri http://127.0.0.1:3000/reservations -Method Get
```

Example with `curl`:

```sh
curl 'http://127.0.0.1:3000/reservations' \
    -H 'Content-Type: application/json' \
    -d '{
        "full_name": "Test name 1",
        "address": "Konemiehentie 2",
        "email": "test@example.com",
        "phone_number": "040 1234567",
        "start_time": "2025-10-20T10:00:00.000000Z",
        "end_time": "2025-10-20T12:00:00.000000Z",
        "internal": true,
        "used_outside_finland": false
    }'
```
Invalid input is rejected with `422 Unprocessable Entity` and a plain-text message naming the problem.
```sh
curl 'http://127.0.0.1:3000/reservations'
```

`GET /reservations` lists pending and approved reservations, without personal data. `from` and `to` (RFC 3339) limit it to reservations overlapping that range; an empty or reversed range returns `[]`:

```sh
curl 'http://127.0.0.1:3000/reservations?from=2025-10-20T00:00:00Z&to=2025-10-27T00:00:00Z'
```

### Viewing and cancelling a reservation

The confirmation email holds a key. With it, `GET /reservations/{key}` returns the reservation's times and status (`pending`, `approved` or `cancelled`) without personal data, and `POST /reservations/{key}/cancel` cancels it.

The email links to pakuvaraus's own cancel page, `<BASE_URL>/reservations/cancel/<key>`. Set `RESERVATION_PAGE_URL` to link to a page on the guild website instead: the link becomes `<RESERVATION_PAGE_URL>/<key>`, and that page uses the two endpoints above.

## Calendar feeds

- `/calendar.ics` is public and has the same reserved times as `GET /reservations`, without personal data.
- Each admin can create a private feed URL on `/admin` that adds the name, email and status of each reservation. Calendar apps can't log in, so the URL contains a secret token; only its hash is stored, and creating a new URL revokes the old one.
- Both feeds are in English; add `?lang=fi` for Finnish. The texts are in `src/calendar/texts.rs`.
