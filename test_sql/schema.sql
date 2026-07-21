CREATE TABLE raw_events (
    id INT PRIMARY KEY,
    user_id INT,
    event_type VARCHAR(50),
    payload TEXT,
    created_at TIMESTAMP
);

CREATE TABLE users (
    id INT PRIMARY KEY,
    name VARCHAR(100),
    email VARCHAR(200)
);

CREATE TABLE dim_event_types (
    id INT PRIMARY KEY,
    name VARCHAR(50)
);

CREATE VIEW user_events AS
SELECT u.name, e.event_type, e.created_at
FROM raw_events e
JOIN users u ON e.user_id = u.id;

CREATE TABLE daily_summary AS
SELECT
    DATE(e.created_at) AS day,
    e.event_type,
    COUNT(*) AS cnt
FROM raw_events e
JOIN dim_event_types d ON e.event_type = d.name
GROUP BY 1, 2;

INSERT INTO daily_summary
SELECT
    DATE(e.created_at) AS day,
    e.event_type,
    COUNT(*) AS cnt
FROM raw_events e
JOIN users u ON e.user_id = u.id
GROUP BY 1, 2;

CREATE VIEW dashboard_metrics AS
SELECT ds.day, ds.event_type, ds.cnt, ue.name
FROM daily_summary ds
JOIN user_events ue ON ds.event_type = ue.event_type;
