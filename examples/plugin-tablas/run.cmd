@echo off
rem En Windows no se puede lanzar main.py directamente: lo abre Python.
python "%~dp0main.py" %*
