-- Minimal legacy ZDash (Core Data) index; materialize as docSet.dsidx in tests.
CREATE TABLE ZTOKEN (Z_PK INTEGER PRIMARY KEY, ZTOKENNAME TEXT, ZTOKENTYPE INTEGER, ZMETAINFORMATION INTEGER);
CREATE TABLE ZTOKENTYPE (Z_PK INTEGER PRIMARY KEY, ZTYPENAME TEXT);
CREATE TABLE ZTOKENMETAINFORMATION (Z_PK INTEGER PRIMARY KEY, ZFILE INTEGER, ZANCHOR TEXT);
CREATE TABLE ZFILEPATH (Z_PK INTEGER PRIMARY KEY, ZPATH TEXT);
INSERT INTO ZTOKENTYPE VALUES (1, 'Function'), (2, 'Guide');
INSERT INTO ZFILEPATH VALUES
  (1, 'compass%20guide.html'),
  (2, 'compass%20guide.html#calibration');
INSERT INTO ZTOKENMETAINFORMATION VALUES
  (1, 1, '//apple_ref/func/trueNorth'),
  (2, 1, 'magnetic%28offset%29'),
  (3, 1, NULL),
  (4, 2, ''),
  (5, 2, '//dash_ref_magnetic%28offset%29/Function/magnetic/0');
INSERT INTO ZTOKEN VALUES
  (1, 'trueNorth', 1, 1),
  (2, 'magneticOffset', 1, 2),
  (3, 'Compass Reference', 2, 3),
  (4, 'calibrateCompass', 2, 4),
  (5, 'adjustMagneticOffset', 1, 5);
